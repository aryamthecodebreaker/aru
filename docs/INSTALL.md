# Install Aru

The quickest way, with no security warnings, is one line. It downloads the latest release from GitHub, checks its SHA-256, installs Aru for your user only (no admin) and opens it. Read the scripts first if you like: [install.sh](https://tryaru.app/install.sh), [install.ps1](https://tryaru.app/install.ps1).

```sh
# Mac or Linux (Terminal)
curl -fsSL https://tryaru.app/install.sh | bash
```

```powershell
# Windows (PowerShell)
irm https://tryaru.app/install.ps1 | iex
```

## Windows

Or download `Aru_<version>_x64-setup.exe` from [Releases](https://github.com/aryamthecodebreaker/aru/releases/latest) (or [tryaru.app](https://tryaru.app)) and run it. It installs for your user only, so no admin is needed. Windows may show "Windows protected your PC" because the installer isn't code-signed yet. Click **More info**, then **Run anyway**.

## Mac

Aru runs on macOS 11 Big Sur or later, on Apple silicon and Intel Macs. The one-line install above is easiest. Or download `Aru_<version>_universal.dmg` from [Releases](https://github.com/aryamthecodebreaker/aru/releases/latest), open it and drag Aru into Applications.

Aru isn't notarised by Apple (that needs a paid Apple Developer ID), so the first time you open it macOS says it can't check it for malicious software. To open it anyway:

1. Open Aru once from Applications and close the warning.
2. Open **System Settings → Privacy & Security**, scroll down to the message about Aru and click **Open Anyway**, then confirm. (On macOS 14 and earlier you can instead right-click Aru in Applications and choose **Open**.)

Or, in Terminal: `xattr -dr com.apple.quarantine /Applications/Aru.app`

You only do this once; updates install by themselves. Closing the window, Cmd+Q or Quit in the Dock only hides Aru's window: the notch keeps running. To stop Aru completely, choose **Quit Aru** from its menu bar icon. On a Mac the pill sits in the menu bar, beside the camera notch if your Mac has one. Aru also shows a menu bar icon, and a Dock icon only while its window is open. The first time Aru reads what's playing, changes dark mode or volume, macOS asks whether Aru may control Spotify, Music or System Events.

What's different on a Mac: Now playing follows Spotify and Apple Music (macOS doesn't share other apps' media), the Volume panel has no per-app list (macOS has one volume for all apps), the colour picker uses macOS's own magnifier, and Lock sleeps the display. Snippets need Accessibility access. Pin on top shows a live copy of a covered window (macOS 12.3 or later) and needs Screen Recording access. macOS forgets both after an update of Aru: remove Aru from the list there with −, then allow it again. Monitor controls change the built-in screen and Apple's own displays, and other monitors on Apple silicon. Passwords live in the login Keychain. If you replace Aru by hand with a newer download, your Mac asks once for its password so the new copy can read them; updates from inside Aru don't ask.

## Linux

Aru runs on 64-bit Linux with GNOME, KDE Plasma, Xfce, Cinnamon and other desktops, and window managers such as i3, bspwm and Sway, on X11 or Wayland. The one-line install above puts the AppImage in `~/.local/bin` and adds Aru to your app menu. Or download from [Releases](https://github.com/aryamthecodebreaker/aru/releases/latest):

- **Ubuntu, Debian, Mint, Pop!_OS:** `Aru_<version>_amd64.deb`, then `sudo apt install ./Aru_<version>_amd64.deb`.
- **Anything else (Fedora, Arch, openSUSE...):** `Aru_<version>_amd64.AppImage`, then `chmod +x Aru_*.AppImage` and run it.

Updates install by themselves: the AppImage replaces itself while you're away; the .deb asks for your password when you click **Update** on the notch.

What's different on Linux:

- **Wayland:** Aru runs through XWayland (on by default in GNOME and KDE), because Wayland doesn't let apps place their own windows or follow the pointer. On GNOME, Aru adds its command bar shortcut to Settings → Keyboard → Custom Shortcuts so it works in every app (Ctrl+Alt+Space, as Alt+Space opens GNOME's window menu). On KDE Plasma the shortcut works in every app too, and shows in System Settings → Shortcuts. Sway, Hyprland and others let only you set shortcuts: have a key run the command that Settings → Command bar shows (`aru --command-bar`, or the AppImage's path with `--command-bar`).
- **Open at login** uses the desktop's autostart folder. Window managers that don't read it (i3, bspwm, Sway, Hyprland) need a line in their own config, such as `exec ~/.local/bin/Aru.AppImage --background`.
- **Now playing** follows every player that shows in your desktop's media controls (Spotify, Firefox, Chrome, VLC, Rhythmbox...). **Volume** works with PipeWire or PulseAudio and has a per-app list.
- **Passwords** live in your keyring (GNOME Keyring or KWallet), unlocked when you log in.
- **Startup apps** lists and switches your XDG autostart entries. **Screen time** reads the window in front (X11 apps only on Wayland, where GNOME also reports idle time).
- **Not on Linux yet:** the font finder, Snippets and 8 of the 35 tools (the ones that hook into Windows or macOS). They're left out of the Tools panel rather than shown greyed out. The colour picker, Screen ruler, Zoom & draw, Mouse helpers, Window hopper, Pin on top, Window layouts, App sets and Text grab need an X11 session: Wayland doesn't let apps see the screen or other apps' windows, so they're left out there too. A tiling window manager (i3, bspwm...) places windows itself, so it has no Window layouts or App sets, and Pin on top only where it can. Text grab reads with Tesseract: Aru shows how to install it if it's missing. Their shortcuts start off; turn on the ones you want in each tool.

## Removing Aru

If you connected Claude Code, press **Disconnect** in Settings → Claude Code first: that puts your own status line back. (On Windows the uninstaller does it for you, for every coding agent. The Microsoft Store version can't: disconnect each agent in Settings before you remove it.)

- **Windows:** Settings → Apps → Installed apps → Aru → Uninstall. Its saved sign-ins go with it. Tick the box there to delete Aru's data too.
- **Mac:** choose **Quit Aru** from the menu bar icon, then drag Aru from Applications to the Bin. Aru's data is in `~/Library/Application Support/dev.aru.app`.
- **Linux, with the .deb:** press **Quit Aru** in Settings → Aru, then `sudo apt remove aru`.
- **Linux, with the one-line install:** press **Quit Aru** in Settings → Aru, then `rm ~/.local/bin/Aru.AppImage ~/.local/share/applications/aru.desktop ~/.config/autostart/Aru.desktop`.

On Linux, Aru's data is in `~/.local/share/dev.aru.app`.

Releases are not code-signed yet. See the [code signing policy](../CODE_SIGNING.md).
