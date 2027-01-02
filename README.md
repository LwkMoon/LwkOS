# LwkOS

A Linux desktop in black and gold, where the dock, the notch and the buddy are the system itself and not apps on top of it.

**Status: the desktop runs, live from a USB stick.** There is an installer, but so far it has only been used in a virtual machine. There is no release yet, and nothing here should go on a computer you need.

LwkOS is built on Debian 13. The kernel, the drivers and the packages come from Debian, the windows are managed by KWin. The desktop on top is LwkOS's own.

## What is here

| Folder | What |
|---|---|
| `shell/` | **LwkShell**, the desktop, in Rust: the dock, the menu bar, the notch, the launcher, screenshots, the wallpaper |
| `glass/` | **LwkGlass**, an effect for KWin: glass that bends and blurs what is behind it, with a light that follows the cursor |
| `views/` | **LwkViews**, an effect for KWin: all windows and desktops at a glance |
| `switcher/` | **LwkSwitcher**: the open apps in a row while you hold the keys |
| `monitor/` | **LwkMonitor**, the task manager: live graphs, every app with its parts, end, force, pause |
| `store/` | **LwkStore**, the app store: everything on Flathub, searched on the PC, one click to get, open, update and remove. Opera GX, Claude, VS Code and the developer tools come straight from their makers or from Debian |
| `files/` | **LwkExplorer**, the file explorer: tabs, two panes, search by name and by the words inside, a quick look with Space, archives, sticks, the trash |
| `settings/` | **LwkSettings**, everything that can be changed in one window, with a search. Updates, backups and printers are in here as well |
| `get/` | **LwkGet**, the downloader: up to 32 connections for a file, videos and songs from more than a thousand sites, torrents, everything that is on a page, a queue with hours and limits, a button for the browser, and a command line |
| `turn/` | **LwkTurn**, the converter: pictures, videos, songs, papers, archives, fonts and lists become other kinds of files. Hold Control while you drag files anywhere, and a ring of everything they can become opens at the cursor. A window, a command line, presets, and folders it looks after |
| `paper/` | **LwkPaper**, for PDFs: read, search, mark, change the words and the pictures, fill in, sign, black out for real, sort and join the pages, read scans, lock with a password |
| `play/` | **LwkPlay**, the games: what is in Steam, Prism Launcher and Heroic, and everything else that is a game, on one shelf |
| `vault/` | **LwkVault**, the passwords: one encrypted file of KeePass, codes that change every half minute, good new ones, and yours from the browser. KeePassXC does the encryption |
| `ask/` | **LwkAsk**, the window that asks for the password, and before a downloaded program is opened |
| `buddy/` | **LwkBuddy**, the one who lives in it |
| `windows/` | **LwkWindows**, a script for KWin: small videos stay in a corner |
| `iso/` | The recipe for the ISO |
| `scripts/` | Builds the packages and the ISO, and tests it in a virtual machine |

## What it does

- **Dock and menu bar**: apps, open windows, your downloads sorted by kind, the icons of apps, Wi-Fi, Bluetooth, the volume of each app, night light, and a gold light while something uses the camera or the microphone
- **Notch**: music with covers, notifications, a calendar, a focus timer, what you copied, a shelf for files, the weather, your year on GitHub, and pop-ups for sound, light and battery
- **All windows at a glance**: three fingers up, or Control and the up arrow. Three fingers sideways change the desktop
- **Controllers**: PlayStation, Xbox, Switch and most others work when you plug them in, and the notch says which one it is
- **Your phone**: messages from an Android phone drop from the notch and are answered there. It rings when it is lost, takes files and what you copied, and its screen opens in a window where mouse and keyboard work, over a cable or Wi-Fi. KDE Connect and scrcpy do this, and nothing goes over the internet. Off until you switch it on
- **FPS in games**: the notch shows how many pictures a second a game really shows, with a line that dips when it stutters. KWin counts them, so nothing is put into the game
- **Windows**: halves and quarters at the edges, picture in picture, and Stage Manager, which keeps one app in the middle
- **From the screen**: screenshots, recordings with sound, the text in any picture without the internet, and colors
- **On the desktop**: a clock with the weather, a calendar, the music and the battery
- **Full power on the charger**: while it is plugged in nothing is held back, whatever the power mode says. A switch turns that off
- **Battery care**: if you want, charging stops at 60, 80 or 90 percent where the laptop allows it, and you see what the last sleep cost
- **History**: the battery and the internet of the last day, week or month in LwkMonitor. It never leaves this PC, and a switch turns it off
- **Lwk, the buddy**: he walks on your dock and your windows, shows you around, opens apps, finds files, flips every switch, tells you what your day looks like, finds out why the PC is slow, runs your own shortcuts, translates, types what you say, reminds you, and quizzes you. To talk he needs a brain: Gemini with a free key, your own Claude Code, any other one with a key or an address of yours, or a small one that lives on the PC and takes over when the internet is gone. You can also just talk: words you pick yourself wake him, and your voice is understood on the PC, without the internet. He can learn how you sound and then listens to nobody else, you can say yes instead of clicking it, and he can have a voice of his own. He can use your apps for you: open, press, type, scroll, with either brain. That is off until you allow it, and you pick how often he asks: every time, once and then not for five minutes, or never. Paying, deleting for good and terminal commands always ask, and you can keep him out of single apps. His questions drop out of the notch, which also shows when he listens, thinks or works. The screen glows while he uses your apps, grabbing the mouse stops him, and passwords are always yours to type. Ask about something on your screen and he looks at it once. Tell him who to write to and he writes the message, email, post or event, shows it to you, and sends it from your own app, on the second desktop if you are busy. He does not write code: he thinks it through with you and hands Claude, Claude Code or ChatGPT a proper prompt. With Claude Code he also looks things up on the web, like the best deal for something. In live mode he listens the whole time, sees the one window you pick, and does things while you go on talking. It runs on the free Gemini key, tells you before you start that your voice and that window go to Google, and the notch shows a red light until you end it. He remembers small things by himself, and you can read, change or delete all of it
- **Your look**: one color for everything, out of seven or any you like, icons as their makers drew them or all in the theme, and whole looks to keep and switch between
- **A wallpaper that lives**: twinkling stars, drifting gold dust, or a video of yours. It stands still on battery and behind a large window
- **Google Drive**: a folder like every other, with a key of your own. rclone does the work
- **What apps may do**: every app from LwkStore with what it can use, and a switch to take it away
- **Updates that can be undone**: before each one LwkOS keeps a copy of the system, and the menu at the start of the PC offers the older ones. Your files never go back
- **Repair LwkOS**: an entry in the menu at the start of the PC, for when the desktop does not come up
- **Backups**: pick a disk, and your files are copied to it once a day. Older versions open like folders
- **Older versions of a file**: LwkOS keeps how your files were, for a week: every hour, every six or once a day, as you like. Right click one in LwkExplorer to see them
- **Programs from elsewhere**: many Windows programs open with a double click, with Wine, which is fetched when the first one is opened. AppImages and `.deb` packages open too. It always asks first
- **Android apps**: an `.apk` opens with a double click and gets a window like every other app. Android itself is fetched when the first one is opened, through Waydroid. Apps that only exist for the processors in phones can't run
- **The disk of Windows** can be looked into, for reading only
- **A second screen or a TV**: side by side, the same picture, or alone
- **Launcher**: apps, sums, your projects, and emoji with their own window

The weather comes from [Open-Meteo](https://open-meteo.com) and your year and your builds from GitHub. Neither is asked anything before you type a city or a name.

The Windows key is Command, like on a Mac. Nothing needs Alt.

| Keys | What |
|---|---|
| Windows + Space | Launcher |
| Windows + Tab | The other apps |
| Windows + ` | The other windows of this app |
| Windows + C, V, X, Z | Copy, paste, cut, undo |
| Windows + W, Q | Close the window, quit the app |
| Windows + M, H | Put the window away, hide the app |
| Windows + Shift + 3, 4 | Screenshot of everything, or of a part |
| Windows + Shift + 5 | Buttons for pictures, text and recordings. Ends a recording too |
| Windows + Shift + 6 | A color from the screen |
| Windows + Shift + 7 | The text from a part of the screen |
| Windows + Shift + P | Picture in picture for the window in front, and back |
| Control + Windows + = | The magnifier, around the cursor |
| Control + Windows + -, 0 | Less of it, and back to normal |
| Control + Windows + Space | Emoji and symbols |
| Control + Windows + left, right | The next desktop |
| Control + Shift + Windows + arrows | Half of the screen. Two arrows: a quarter |
| Control + Windows + F | Fill the screen |
| Control + Windows + B | Lwk, the buddy, comes to you |
| Windows + Shift + Space | Say something to him |
| Windows + Shift + 8 | He translates the text you marked |
| Windows + Shift + 9 | He types what you say |
| Windows + Shift + 0 | Reads the marked text out loud, or stops |
| Control + Shift + Escape | LwkMonitor |
| Control + Windows + Q | Lock |
| Control + Windows + K | The next language of the keyboard |

In a terminal, Control and C still stops a program. `lwk off mac_keys` gives the normal keys back.

## Everything has a switch

Click the moon, or use the terminal:

```
lwk list
lwk off halo
lwk on corners      # the lower corners show all windows
lwk glass frost     # bend, frost or solid
lwk color #6fa8ff   # everything in another color, or moon
lwk icons theme     # theme or original
lwk look save Work  # keeps how it looks. Use or forget it the same way
lwk on stage        # one app in the middle
lwk controllers     # which ones are plugged in
lwk phone screen    # the screen of your phone in a window
lwk phone ring      # finds it under the sofa
lwk phone send a.pdf
lwk fps line        # how smooth a game runs: number, line or all
lwk power quiet     # quiet, normal or fast
lwk get             # downloads what you copied
lwkget send FILE    # to a phone or PC in the same Wi-Fi that has LocalSend
lwkget get LINK     # the same without a window, lwkget help shows the rest
lwkturn to jpg *.heic   # lwkturn help shows the rest
lwkpaper a.pdf      # opens it
lwk guide           # everything LwkOS can do, with a search, and it shows you
lwk store discord   # looks for it in LwkStore
lwk rest 10         # dark after 10 minutes without you, or never
lwk weather Karachi
lwk screens same    # beside, same, other or own
lwk reset
```

If the screen has trouble with the glass, add `lwk.glass=solid` to the start options. `lwk.met` there leaves the welcome out.

## Build it

With Docker, from a clean copy:

```
docker run --rm -v "$PWD:/src" -w /src debian:trixie sh scripts/packages.sh --deps
docker run --rm --privileged -v "$PWD:/src" -w /src debian:trixie sh scripts/iso.sh
```

The ISO ends up in `out/`.

## Where it goes

1. **Dock**: launcher, folders, open windows
2. **Notch**: music, notifications, calendar, control centre
3. **Buddy**: he lives on the dock
4. **A real system**: installer, start and login screens, files, updates
5. **Every app**: Windows and Android apps behind a double click
6. **Light and fast**: memory, processor, disk and speed, measured and made better
7. **Alpha**

The dock, notch and buddy exist for Windows already: [LwkDock](https://github.com/LwkMoon/LwkDock), [LwkNotch](https://github.com/LwkMoon/LwkNotch), [LwkBuddy](https://github.com/LwkMoon/LwkBuddy).

## Licence

MIT, except `glass/`. LwkGlass is made from the blur effect of KWin by Fredrik Höglund, Philipp Knechtges, Alex Nemeth and Vlad Zahorodnii, and is under the GPL, version 2 or later (`glass/COPYING`).

The logos of other apps in the theme are made from [Simple Icons](https://simpleicons.org) (CC0). They belong to their owners.

The buddy hears English, and if you want Urdu and Hindi, with [TinyASR](https://github.com/dkaraush/tinyasr) by Telegram (Apache 2.0) and [whisper.cpp](https://github.com/ggml-org/whisper.cpp), finds voices with [Silero VAD](https://github.com/snakers4/silero-vad) (MIT), and thinks offline with [llama.cpp](https://github.com/ggml-org/llama.cpp), also both MIT. He only fetches what you turn on: voices from [Piper](https://huggingface.co/rhasspy/piper-voices), which each have their own terms, the one that tells voices apart from [WeSpeaker](https://github.com/wenet-e2e/wespeaker) (CC BY 4.0), and the small brains from [Qwen](https://huggingface.co/Qwen) (Apache 2.0).

LwkOS is based on Debian and is not part of the Debian or KDE projects.
