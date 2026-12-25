//! The mail lists the Inbox showed last. The main window is let go a minute
//! after it closes, and its lists with it; from here the next one shows mail
//! at once, and asks the server behind it as ever. In memory only, never on
//! disk: senders, subjects and the first words, not the mail itself.

use std::collections::{HashMap, HashSet};

use crate::google::gmail::MessageSummary;

/// The Inbox's own views (Primary, Everything, Unread, Starred) are made of
/// these. A list for anything typed in the search box isn't kept.
const VIEW: &[&str] = &["in:inbox", "category:primary", "is:unread", "is:starred"];
const MAX_LISTS: usize = 8;
const MAX_BYTES: usize = 1 << 20;
/// Changes remembered for the lists being read while they happened.
const MAX_CHANGES: usize = 200;

struct List {
    accounts: Vec<String>,
    q: String,
    /// When it was asked for, on `Kept::clock`.
    asked: u64,
    messages: Vec<MessageSummary>,
    pages: HashMap<String, String>,
}

enum Change {
    /// Labels added to and taken off one mail.
    Labels { account: String, id: String, add: Vec<String>, remove: Vec<String> },
    /// An account that was removed or signed out.
    Gone(String),
}

#[derive(Default)]
pub struct Kept {
    /// Counts up with every list asked for and every change.
    clock: u64,
    /// The newest last.
    lists: Vec<List>,
    changes: Vec<(u64, Change)>,
}

/// `change`, on the mails that answer the search `q`.
fn apply(change: &Change, q: &str, messages: &mut Vec<MessageSummary>, pages: &mut HashMap<String, String>) {
    match change {
        Change::Gone(email) => {
            messages.retain(|m| m.account != *email);
            pages.remove(email);
        }
        Change::Labels { account, id, add, remove } => {
            let is = |list: &[String], label: &str| list.iter().any(|l| l == label);
            let view = |word: &str| q.split_whitespace().any(|w| w == word);
            let leaves = is(add, "TRASH")
                || is(remove, "INBOX") && view("in:inbox")
                || is(remove, "UNREAD") && view("is:unread")
                || is(remove, "STARRED") && view("is:starred");
            let this = |m: &MessageSummary| m.id == *id && m.account == *account;
            if leaves {
                messages.retain(|m| !this(m));
            }
            for m in messages.iter_mut().filter(|m| this(m)) {
                m.unread = (m.unread || is(add, "UNREAD")) && !is(remove, "UNREAD");
                m.starred = (m.starred || is(add, "STARRED")) && !is(remove, "STARRED");
            }
        }
    }
}

impl List {
    fn bytes(&self) -> usize {
        let texts = |m: &MessageSummary| m.account.len() + m.id.len() + m.thread_id.len() + m.from.len() + m.from_name.len() + m.subject.len() + m.snippet.len();
        self.messages.iter().map(|m| std::mem::size_of::<MessageSummary>() + texts(m)).sum()
    }
}

impl Kept {
    /// A list is about to be asked for: hand the answer to `keep` with this.
    pub fn asked(&mut self) -> u64 {
        self.clock += 1;
        self.clock
    }

    /// The server may have answered from before what was done since `asked`:
    /// make its answer say so too, or an archived mail would come back.
    pub fn settle(&self, asked: u64, q: &str, messages: &mut Vec<MessageSummary>, pages: &mut HashMap<String, String>) {
        self.changes.iter().filter(|(when, _)| *when > asked).for_each(|(_, c)| apply(c, q, messages, pages));
    }

    /// Keep a first page, settled. An account in `failed` answered with an error and no
    /// mail: what was kept of it stays.
    pub fn keep(&mut self, asked: u64, accounts: &[String], q: &str, messages: &[MessageSummary], pages: &HashMap<String, String>, failed: &HashSet<&String>) {
        if q.is_empty() || !q.split_whitespace().all(|w| VIEW.contains(&w)) {
            return;
        }
        let at = self.lists.iter().position(|l| l.accounts == accounts && l.q == q);
        if at.is_some_and(|i| self.lists[i].asked > asked) {
            return; // a later one answered first
        }
        let last = at.map(|i| self.lists.remove(i));
        let mut list = List { accounts: accounts.to_vec(), q: q.to_string(), asked, messages: messages.to_vec(), pages: pages.clone() };
        if let Some(last) = last {
            list.messages.extend(last.messages.into_iter().filter(|m| failed.contains(&m.account)));
            list.pages.extend(last.pages.into_iter().filter(|(a, _)| failed.contains(a)));
            list.messages.sort_by_key(|m| std::cmp::Reverse(m.date));
        }
        if self.changes.len() == MAX_CHANGES && self.changes[0].0 > asked {
            return; // some changes since are no longer known
        }
        self.lists.push(list);
        while self.lists.len() > MAX_LISTS || self.lists.iter().map(List::bytes).sum::<usize>() > MAX_BYTES {
            self.lists.remove(0);
        }
    }

    /// The list for exactly these accounts and this view, if there is mail in it.
    pub fn last(&self, accounts: &[String], q: &str) -> Option<(Vec<MessageSummary>, HashMap<String, String>)> {
        let l = self.lists.iter().find(|l| l.accounts == accounts && l.q == q)?;
        (!l.messages.is_empty()).then(|| (l.messages.clone(), l.pages.clone()))
    }

    fn change(&mut self, change: Change) {
        self.clock += 1;
        self.lists.iter_mut().for_each(|l| apply(&change, &l.q, &mut l.messages, &mut l.pages));
        if self.changes.len() == MAX_CHANGES {
            self.changes.remove(0);
        }
        self.changes.push((self.clock, change));
    }

    /// Aru read, archived, starred or binned a mail. The answer is for `refused`.
    pub fn changed(&mut self, account: &str, id: &str, add: &[String], remove: &[String]) -> u64 {
        self.change(Change::Labels { account: account.into(), id: id.into(), add: add.to_vec(), remove: remove.to_vec() });
        self.clock
    }

    /// The mail server refused that change: lists still being read are right without it.
    pub fn refused(&mut self, change: u64) {
        self.changes.retain(|(when, _)| *when != change);
    }

    /// An account was removed or signed out: nothing of it stays.
    pub fn forget(&mut self, email: &str) {
        self.change(Change::Gone(email.into()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const Q: &str = "in:inbox category:primary";

    fn mail(account: &str, id: &str, date: i64) -> MessageSummary {
        let s = String::from;
        MessageSummary { account: s(account), id: s(id), thread_id: s(id), from: s("sam@example.com"), from_name: s("Sam"), subject: s("Hello"), snippet: s("Hi"), date, unread: true, starred: false, has_attachment: false }
    }
    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }
    fn put(k: &mut Kept, asked: u64, accounts: &[&str], q: &str, messages: &[MessageSummary], failed: &[&str]) {
        let failed = names(failed);
        let (mut messages, mut pages) = (messages.to_vec(), HashMap::new());
        k.settle(asked, q, &mut messages, &mut pages);
        k.keep(asked, &names(accounts), q, &messages, &pages, &failed.iter().collect());
    }
    fn ids(k: &Kept, accounts: &[&str], q: &str) -> Vec<String> {
        k.last(&names(accounts), q).map(|(m, _)| m.into_iter().map(|m| m.id).collect()).unwrap_or_default()
    }

    #[test]
    fn gives_back_only_the_list_asked_for() {
        let mut k = Kept::default();
        let t = k.asked();
        put(&mut k, t, &["a", "b"], Q, &[mail("a", "1", 1)], &[]);
        put(&mut k, t, &["a", "b"], "in:inbox invoice", &[mail("a", "1", 1)], &[]);
        assert_eq!(ids(&k, &["a", "b"], Q), ["1"]);
        assert!(ids(&k, &["a"], Q).is_empty());
        assert!(ids(&k, &["a", "b"], "in:inbox").is_empty());
        assert!(ids(&k, &["a", "b"], "in:inbox invoice").is_empty(), "a search was kept");
    }

    #[test]
    fn mail_dealt_with_does_not_come_back() {
        let mut k = Kept::default();
        let views = [Q, "in:inbox", "in:inbox is:unread", "is:starred"];
        let all = ["1", "2", "3", "4"].map(|id| MessageSummary { starred: true, ..mail("a", id, 9) });
        let t = k.asked();
        views.iter().for_each(|q| put(&mut k, t, &["a"], q, &all, &[]));
        // Asked for before the changes, answered after them.
        let slow = k.asked();
        k.changed("a", "1", &[], &names(&["INBOX"]));
        k.changed("a", "2", &names(&["TRASH"]), &[]);
        k.changed("a", "3", &[], &names(&["UNREAD"]));
        k.changed("a", "4", &[], &names(&["STARRED"]));
        for _ in 0..2 {
            assert_eq!(ids(&k, &["a"], Q), ["3", "4"]);
            assert_eq!(ids(&k, &["a"], "in:inbox"), ["3", "4"]);
            assert_eq!(ids(&k, &["a"], "in:inbox is:unread"), ["4"]);
            assert_eq!(ids(&k, &["a"], "is:starred"), ["1", "3"]);
            let (m, _) = k.last(&names(&["a"]), Q).unwrap();
            assert!(!m[0].unread && m[0].starred && m[1].unread && !m[1].starred);
            views.iter().for_each(|q| put(&mut k, slow, &["a"], q, &all, &[]));
        }
        // Asked for afterwards: what the server says goes.
        let t = k.asked();
        put(&mut k, t, &["a"], Q, &all, &[]);
        assert_eq!(ids(&k, &["a"], Q), ["1", "2", "3", "4"]);
    }

    #[test]
    fn a_removed_account_is_gone_everywhere() {
        let mut k = Kept::default();
        let t = k.asked();
        let both = [mail("a", "1", 2), mail("b", "2", 1)];
        put(&mut k, t, &["a", "b"], Q, &both, &[]);
        put(&mut k, t, &["b"], Q, &both[1..], &[]);
        k.forget("b");
        // One more answer that was already on its way.
        put(&mut k, t, &["b"], Q, &both[1..], &[]);
        assert_eq!(ids(&k, &["a", "b"], Q), ["1"]);
        assert!(k.last(&names(&["b"]), Q).is_none());
        assert!(k.lists.iter().all(|l| l.messages.iter().all(|m| m.account == "a")));
    }

    #[test]
    fn a_failed_or_late_answer_does_not_empty_it() {
        let mut k = Kept::default();
        let (first, second) = (k.asked(), k.asked());
        put(&mut k, second, &["a", "b"], Q, &[mail("a", "1", 2), mail("b", "2", 1)], &[]);
        put(&mut k, first, &["a", "b"], Q, &[], &[]);
        assert_eq!(ids(&k, &["a", "b"], Q), ["1", "2"]);
        let t = k.asked();
        put(&mut k, t, &["a", "b"], Q, &[mail("a", "3", 3)], &["b"]);
        assert_eq!(ids(&k, &["a", "b"], Q), ["3", "2"]);
        // Really empty now: nothing to show, so the window waits as it always did.
        let t = k.asked();
        put(&mut k, t, &["a", "b"], Q, &[], &[]);
        assert!(k.last(&names(&["a", "b"]), Q).is_none());
    }

    #[test]
    fn a_refused_change_is_not_made_to_a_list_on_its_way() {
        let mut k = Kept::default();
        let t = k.asked();
        let change = k.changed("a", "1", &[], &names(&["INBOX"]));
        k.refused(change);
        put(&mut k, t, &["a"], Q, &[mail("a", "1", 1)], &[]);
        assert_eq!(ids(&k, &["a"], Q), ["1"]);
    }

    #[test]
    fn stays_small() {
        let mut k = Kept::default();
        let mut huge = mail("a", "1", 1);
        huge.snippet = "x".repeat(MAX_BYTES / 3);
        for n in 0..20 {
            let t = k.asked();
            put(&mut k, t, &[&format!("{n}")], Q, std::slice::from_ref(&huge), &[]);
            assert!(k.lists.iter().map(List::bytes).sum::<usize>() <= MAX_BYTES);
        }
        assert_eq!(ids(&k, &["19"], Q), ["1"]);
        for n in 0..500 {
            let t = k.asked();
            put(&mut k, t, &[&format!("{n}")], Q, &[mail("a", "1", 1)], &[]);
            k.changed("a", "x", &[], &[]);
        }
        assert!(k.lists.len() == MAX_LISTS && k.changes.len() == MAX_CHANGES);
    }
}
