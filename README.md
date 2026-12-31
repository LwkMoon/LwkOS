# LwkOS

A Linux desktop in black and gold, where the dock, the notch and the buddy are the system itself and not apps on top of it.

**Status: step 0, a proof.** There is no release yet, and nothing here should go on a computer you need.

LwkOS is built on Debian 13. The kernel, the drivers and the packages come from Debian, the windows are managed by KWin. The desktop on top is LwkOS's own.

## What is here

| Folder | What |
|---|---|
| `shell/` | **LwkShell**, the desktop, in Rust: the bar, the panel with the switches, the wallpaper |
| `glass/` | **LwkGlass**, an effect for KWin: glass that bends and blurs what is behind it, with a light that follows the cursor |
| `iso/` | The recipe for the ISO |
| `scripts/` | Builds the packages and the ISO, and tests it in a virtual machine |

Step 0 answers one question: does glass that bends run smoothly on an old laptop? Click the play button in the bar for a test drive. The bar moves for twelve seconds and then tells you how even it was.

## Everything has a switch

Click the moon, or use the terminal:

```
lwk list
lwk off halo
lwk on seconds
lwk glass frost     # bend, frost or solid
lwk reset
```

If the screen has trouble with the glass, add `lwk.glass=solid` to the start options.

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
6. **Alpha**

The dock, notch and buddy exist for Windows already: [LwkDock](https://github.com/LwkMoon/LwkDock), [LwkNotch](https://github.com/LwkMoon/LwkNotch), [LwkBuddy](https://github.com/LwkMoon/LwkBuddy).

## Licence

MIT, except `glass/`. LwkGlass is made from the blur effect of KWin by Fredrik Höglund, Philipp Knechtges, Alex Nemeth and Vlad Zahorodnii, and is under the GPL, version 2 or later (`glass/COPYING`).

LwkOS is based on Debian and is not part of the Debian or KDE projects.
