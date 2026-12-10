"""Ask real IMAP servers how they answer a wrong app password, so Aru's
sign-in errors can be matched against what servers actually say. Uses made
up accounts only; nothing here signs in to anyone's mail."""
import imaplib
import socket

HOSTS = [
    ("imap.gmail.com", "aru.probe.test.4821@gmail.com"),
    ("imap.gmail.com", "aru.probe.test.4821@gmail.com", "My normal Passw0rd!"),
    ("imap.mail.yahoo.com", "aru.probe.test.4821@yahoo.com"),
    ("imap.mail.me.com", "aru.probe.test.4821@icloud.com"),
    ("imap.mail.me.com", "aru.probe.test.4821"),
    ("imap.zoho.com", "aru.probe.test.4821@zohomail.com"),
    ("imap.zoho.in", "aru.probe.test.4821@zohomail.in"),
    ("imap.aol.com", "aru.probe.test.4821@aol.com"),
    ("imap.fastmail.com", "aru.probe.test.4821@fastmail.com"),
    ("imap.gmx.com", "aru.probe.test.4821@gmx.com"),
    ("imap.mail.com", "aru.probe.test.4821@mail.com"),
    ("imap.yandex.com", "aru.probe.test.4821@yandex.com"),
    ("outlook.office365.com", "aru.probe.test.4821@outlook.com"),
    ("imap-mail.outlook.com", "aru.probe.test.4821@hotmail.com"),
    ("imap.outlook.com", "aru.probe.test.4821@outlook.com"),
]

for entry in HOSTS:
    host, user = entry[0], entry[1]
    pw = entry[2] if len(entry) > 2 else "abcdefghijklmnop"
    print(f"=== {host} as {user}")
    try:
        socket.setdefaulttimeout(20)
        m = imaplib.IMAP4_SSL(host, 993)
        print("greeting:", m.welcome)
        print("caps:", " ".join(m.capabilities))
        try:
            print("login:", m.login(user, pw))
        except imaplib.IMAP4.error as e:
            print("login error:", e)
        try:
            m.logout()
        except Exception:
            pass
    except Exception as e:
        print("connect error:", type(e).__name__, e)
