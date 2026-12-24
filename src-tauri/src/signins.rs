//! Saved sign-ins on a Mac, kept so that an update never brings up "Aru wants
//! to use your confidential information stored in ... in your keychain".
//!
//! The Keychain lets an item be read only by the app that made it. Without an
//! Apple Developer ID, macOS knows an app only by the fingerprint of that one
//! build, so every new version of Aru is a stranger to what the last one saved
//! and the Mac asks for the login password, once per item. A certificate of
//! our own wouldn't help: for anything Apple didn't sign, the Keychain goes by
//! the fingerprint (`partitionIdForProcess` in Apple's securityd).
//!
//! So the new version saves them itself. Once an update is verified and in
//! place, the old version, which may read the sign-ins, passes them to the new
//! one over a pipe (`aru --adopt-signins`) and the new one makes the Keychain
//! item afresh. The item stays closed to every other app throughout.
//!
//! All sign-ins share one item, so when Aru is replaced by hand (a downloaded
//! disk image) the Mac asks once rather than once per account. Versions up to
//! 0.3.24 kept one item each; those move over the first time they're read.

use std::collections::{BTreeMap, BTreeSet};

pub const MAIN: &str = "signins";
/// Holds a full copy while MAIN is being replaced, so quitting halfway
/// through never loses anything.
pub const SPARE: &str = "signins.new";

pub type SignIns = BTreeMap<String, String>;

pub enum Got {
    Value(String),
    Missing,
    /// It's there, but the Mac would have to ask first, or the answer was no.
    Blocked,
}

pub trait Keychain {
    /// `ask`: whether the Mac may show its password prompt.
    fn get(&self, name: &str, ask: bool) -> Got;
    /// Makes a new item, which this build of Aru then owns.
    fn add(&self, name: &str, value: &str) -> Result<(), String>;
    /// Works on items another version made, too, and never asks.
    fn remove(&self, name: &str);
}

/// Replaces the shared item with one this build owns.
pub fn replace(k: &impl Keychain, all: &SignIns) -> Result<(), String> {
    let text = serde_json::to_string(all).map_err(|e| e.to_string())?;
    let present = |name: &str| !matches!(k.get(name, false), Got::Missing);
    if present(MAIN) {
        k.remove(SPARE);
        k.add(SPARE, &text)?;
        k.remove(MAIN);
    }
    match k.add(MAIN, &text) {
        Ok(()) => {
            k.remove(SPARE);
            Ok(())
        }
        // MAIN is gone and SPARE has everything: that's what gets read next.
        Err(_) if !present(MAIN) && matches!(k.get(SPARE, false), Got::Value(v) if v == text) => Ok(()),
        Err(e) => Err(e),
    }
}

/// What the Keychain says about the shared item without asking the user.
pub fn state(k: &impl Keychain) -> &'static str {
    for slot in [MAIN, SPARE] {
        match k.get(slot, false) {
            Got::Value(_) => return "ok",
            Got::Blocked => return "would ask",
            Got::Missing => {}
        }
    }
    "none"
}

type HandOver = Box<dyn Fn(&SignIns) -> Result<(), String> + Send>;

pub struct Vault<K> {
    keychain: K,
    /// Everything in the shared item, once read. The Keychain isn't asked again.
    all: Option<SignIns>,
    /// Items the user said no to. Not asked about again until Aru restarts:
    /// mail syncs every few minutes, and so would the prompt.
    refused: BTreeSet<String>,
    /// Set once a newer Aru is on disk: from then on that one does the saving.
    newer: Option<HandOver>,
}

impl<K: Keychain> Vault<K> {
    pub fn new(keychain: K) -> Self {
        Self { keychain, all: None, refused: BTreeSet::new(), newer: None }
    }

    /// Reads one item, asking the user at most once per run unless `insist`.
    /// The bool is whether the user had to be asked.
    fn fetch(&mut self, name: &str, insist: bool) -> Result<Option<(String, bool)>, String> {
        match self.keychain.get(name, false) {
            Got::Value(v) => return Ok(Some((v, false))),
            Got::Missing => return Ok(None),
            Got::Blocked if self.refused.contains(name) && !insist => return Err("not allowed".into()),
            Got::Blocked => {}
        }
        match self.keychain.get(name, true) {
            Got::Value(v) => {
                self.refused.remove(name);
                Ok(Some((v, true)))
            }
            Got::Missing => Ok(None),
            Got::Blocked => {
                self.refused.insert(name.to_owned());
                Err("not allowed".into())
            }
        }
    }

    fn load(&mut self, insist: bool) -> Result<&mut SignIns, String> {
        if self.all.is_none() {
            let mut found = SignIns::new();
            for slot in [MAIN, SPARE] {
                if let Some((text, asked)) = self.fetch(slot, insist)? {
                    found = serde_json::from_str(&text).unwrap_or_default();
                    // "Allow" lets Aru in once, "Always Allow" for good. Making
                    // the item our own turns the first into the second.
                    if asked {
                        let _ = replace(&self.keychain, &found);
                    }
                    break;
                }
            }
            self.all = Some(found);
        }
        Ok(self.all.get_or_insert_default())
    }

    fn save(&self) -> Result<(), String> {
        let Some(all) = &self.all else { return Ok(()) };
        match &self.newer {
            Some(hand_over) => hand_over(all),
            None => replace(&self.keychain, all),
        }
    }

    pub fn read(&mut self, name: &str) -> Result<Option<String>, String> {
        if let Some(v) = self.load(false)?.get(name) {
            return Ok(Some(v.clone()));
        }
        // An item of its own, from 0.3.24 or older.
        let Some((value, _)) = self.fetch(name, false)? else { return Ok(None) };
        self.load(false)?.insert(name.to_owned(), value.clone());
        if self.save().is_ok() {
            self.keychain.remove(name);
        }
        Ok(Some(value))
    }

    pub fn write(&mut self, name: &str, value: &str) -> Result<(), String> {
        // Without the others first, saving this one would wipe them.
        self.load(true)?.insert(name.to_owned(), value.to_owned());
        self.save()?;
        self.keychain.remove(name);
        Ok(())
    }

    pub fn delete(&mut self, name: &str) -> Result<(), String> {
        if self.load(true)?.remove(name).is_some() {
            self.save()?;
        }
        self.keychain.remove(name);
        Ok(())
    }

    /// Before an update replaces the app on disk: have the sign-ins in memory,
    /// if that takes no prompt. Afterwards this process no longer matches the
    /// app on disk, and the Keychain may treat it as a stranger as well.
    pub fn before_update(&mut self) {
        if self.all.is_none() && state(&self.keychain) == "ok" {
            let _ = self.load(false);
        }
    }

    /// The new version is in place: let it make the item its own.
    pub fn after_update(&mut self, hand_over: HandOver) -> Result<(), String> {
        self.newer = Some(hand_over);
        if self.all.as_ref().is_none_or(|a| a.is_empty()) {
            return Ok(());
        }
        self.save()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    /// The Mac's rules: only the build that made an item reads it unasked.
    #[derive(Default)]
    struct Mac {
        items: RefCell<BTreeMap<String, (u32, String)>>,
        prompts: Cell<u32>,
        says_no: Cell<bool>,
        /// `add` fails once this many have worked.
        adds_left: Cell<Option<u32>>,
    }

    #[derive(Clone)]
    struct Build(u32, Rc<Mac>);

    impl Keychain for Build {
        fn get(&self, name: &str, ask: bool) -> Got {
            let items = self.1.items.borrow();
            let Some((owner, value)) = items.get(name) else { return Got::Missing };
            if *owner == self.0 {
                return Got::Value(value.clone());
            }
            if ask {
                self.1.prompts.set(self.1.prompts.get() + 1);
                if !self.1.says_no.get() {
                    return Got::Value(value.clone());
                }
            }
            Got::Blocked
        }
        fn add(&self, name: &str, value: &str) -> Result<(), String> {
            if let Some(n) = self.1.adds_left.get() {
                self.1.adds_left.set(Some(n.checked_sub(1).ok_or("full")?));
            }
            let mut items = self.1.items.borrow_mut();
            if items.contains_key(name) {
                return Err("duplicate".into());
            }
            items.insert(name.into(), (self.0, value.into()));
            Ok(())
        }
        fn remove(&self, name: &str) {
            self.1.items.borrow_mut().remove(name);
        }
    }

    fn vault(build: u32, mac: &Rc<Mac>) -> Vault<Build> {
        Vault::new(Build(build, mac.clone()))
    }

    #[test]
    fn an_update_hands_the_sign_ins_over_without_a_prompt() {
        let mac = Rc::new(Mac::default());
        let mut old = vault(1, &mac);
        old.write("a", "1").unwrap();
        old.write("b", "2").unwrap();

        let mut old = vault(1, &mac);
        old.before_update();
        // The pipe to the new version, minus the process.
        let (all, new) = (std::sync::mpsc::channel::<SignIns>(), Build(2, mac.clone()));
        let tx = all.0;
        old.after_update(Box::new(move |s| tx.send(s.clone()).map_err(|e| e.to_string()))).unwrap();
        replace(&new, &all.1.recv().unwrap()).unwrap();

        let mut new = vault(2, &mac);
        assert_eq!(new.read("a").unwrap().as_deref(), Some("1"));
        assert_eq!(new.read("b").unwrap().as_deref(), Some("2"));
        assert_eq!(mac.prompts.get(), 0);

        // A token the old version renews before it quits goes the same way.
        old.write("a", "3").unwrap();
        assert_eq!(all.1.recv().unwrap()["a"], "3");
    }

    #[test]
    fn items_from_older_versions_move_over_and_ask_once_each() {
        let mac = Rc::new(Mac::default());
        for n in ["google.oauth.client", "google.rt.x"] {
            Build(1, mac.clone()).add(n, n).unwrap();
        }
        for _ in 0..3 {
            let mut new = vault(2, &mac);
            for n in ["google.oauth.client", "google.rt.x"] {
                assert_eq!(new.read(n).unwrap().as_deref(), Some(n));
            }
            assert_eq!(new.read("other").unwrap(), None);
        }
        assert_eq!(mac.prompts.get(), 2);
        assert_eq!(mac.items.borrow().keys().collect::<Vec<_>>(), [MAIN]);
    }

    #[test]
    fn replacing_the_app_by_hand_asks_once_for_everything() {
        let mac = Rc::new(Mac::default());
        vault(1, &mac).write("a", "1").unwrap();
        vault(1, &mac).write("b", "2").unwrap();
        for _ in 0..3 {
            assert_eq!(vault(2, &mac).read("a").unwrap().as_deref(), Some("1"));
        }
        assert_eq!(mac.prompts.get(), 1);
    }

    #[test]
    fn a_no_is_respected_and_loses_nothing() {
        let mac = Rc::new(Mac::default());
        vault(1, &mac).write("a", "1").unwrap();
        mac.says_no.set(true);
        let mut new = vault(2, &mac);
        for _ in 0..5 {
            assert!(new.read("a").is_err());
        }
        assert_eq!(mac.prompts.get(), 1);
        // Adding an account asks again, and won't save over what it can't see.
        assert!(new.write("b", "2").is_err());
        assert_eq!(mac.prompts.get(), 2);
        mac.says_no.set(false);
        new.write("b", "2").unwrap();
        assert_eq!(vault(2, &mac).read("a").unwrap().as_deref(), Some("1"));
        // Nor does an update pass on what the old version couldn't read.
        let mut third = vault(3, &mac);
        third.before_update();
        third.after_update(Box::new(|_| panic!("nothing to hand over"))).unwrap();
    }

    #[test]
    fn quitting_or_failing_halfway_keeps_every_sign_in() {
        for adds in 0..3 {
            let mac = Rc::new(Mac::default());
            vault(1, &mac).write("a", "1").unwrap();
            mac.adds_left.set(Some(adds));
            let saved = vault(1, &mac).write("b", "2").is_ok();
            mac.adds_left.set(None);
            let mut again = vault(1, &mac);
            assert_eq!(again.read("a").unwrap().as_deref(), Some("1"), "{adds}");
            assert_eq!(again.read("b").unwrap().is_some(), saved, "{adds}");
            again.write("c", "3").unwrap();
            assert_eq!(vault(1, &mac).read("a").unwrap().as_deref(), Some("1"), "{adds}");
            assert_eq!(mac.items.borrow().keys().collect::<Vec<_>>(), [MAIN]);
        }
    }

    #[test]
    fn delete_removes_both_kinds() {
        let mac = Rc::new(Mac::default());
        Build(1, mac.clone()).add("old", "x").unwrap();
        let mut v = vault(1, &mac);
        v.write("a", "1").unwrap();
        v.delete("a").unwrap();
        v.delete("old").unwrap();
        assert_eq!(vault(1, &mac).read("a").unwrap(), None);
        assert_eq!(vault(1, &mac).read("old").unwrap(), None);
    }
}
