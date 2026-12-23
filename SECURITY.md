# Security

Aru reads your mail, calendar and money on your computer, so security reports matter a lot.

**Please report a vulnerability privately:** use [Report a vulnerability](https://github.com/aryamthecodebreaker/aru/security/advisories/new) on the repository's Security tab. Don't open a public issue.

Helpful to include: the Aru version, what an attacker could do, and how to reproduce it. You'll get a reply within a few days.

## What Aru does to stay safe

- No Aru server and no telemetry. Aru only talks to the services behind the features you use; [PRIVACY.md](PRIVACY.md#what-aru-connects-to) lists every one.
- Passwords and tokens live in your system's own store (Credential Manager on Windows, Keychain on a Mac, the keyring on Linux), never in the database or logs.
- Email HTML is sanitised before it's shown, and remote images are blocked by default.
- The Claude Code bridge listens on `127.0.0.1` only and needs a random per-install token. Nothing it receives leaves the computer.
- Share mouse is the one feature other computers can reach. It listens on your network (TCP 47811, UDP 47812) only while it's on, and answers only a computer that proves it knows your pairing code.
- Updates are signed; Aru refuses an update whose signature doesn't match.
