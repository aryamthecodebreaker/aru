# Connect your email (about a minute)

Aru needs no account of its own, no API keys and no server. Gmail connects with **Sign in with Google** through a free Google key you make yourself (Aru walks you through it), and other mail over IMAP with an **app password**. Calendars come from their private iCal link. Events you add in Aru stay on your computer unless you pick a Google account under **Save to**, which saves that event to that Google Calendar. Everything else stays on your computer: passwords and links sit in Windows Credential Manager, the macOS Keychain or your Linux keyring, and data in a local SQLite file.

The last stop of the first-run tour does this for you, or find it later in Settings → Email accounts.

1. Type your email.
2. **Gmail:** Aru shows six short steps to make your own free Google key (a Google Cloud project with Gmail and Calendar turned on, and you added as a test user). When you download the key, Aru finds it in your Downloads folder and signs you in with Google. Prefer an app password? Choose **Other way** (it needs 2-Step Verification on).
   **Other mail:** click **Get an app password**, create one named Aru and copy it. Aru picks it up from your clipboard and connects by itself.
3. Calendar: click **Open my calendar settings**, which opens the right page in Google Calendar, and copy **Secret address in iCal format**. Aru picks that up from your clipboard too. On iCloud, share your calendar as a public calendar and copy its link. You can skip this step.

This works with Gmail, Zoho, iCloud, Yahoo, Fastmail, AOL and most other IMAP mail. Outlook.com doesn't work yet, because Microsoft no longer accepts app passwords from other apps.
