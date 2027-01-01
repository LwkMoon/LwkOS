# LwkOS on a real laptop: what to check

LwkOS runs here from a USB stick, in memory. It is Debian 13 with its own desktop (KWin on Wayland, LwkShell, Lwk the buddy).
The image is commit 468ef10 of https://github.com/LwkMoon/LwkOS . The laptop is a Dell Latitude from about 2015: 8 GB, Intel graphics.

## Rules

- **Never touch the disk inside the laptop.** Windows lives there. Do not mount, format, repair or change it, and do not start "Install LwkOS".
- Only look and measure. Change a setting only if a test says so, and put it back.
- The Alt key of this laptop is broken, and nothing may need it. The Windows key is the command key.
- No cable to the phone: it works over Wi-Fi only. The phone runs Android 11 or newer.
- The password is `live`. Never ask for any other password or key in the chat.
- Do not install programs for Windows or Android on the stick: everything lives in memory and there is no room for them.
- **Everything on the stick is gone after a restart.** So the report at the end has to be sent somewhere before that.

## Part 1: measured in the terminal

Write every result to `~/laptop-check.txt`.

1. The machine: `cat /sys/class/dmi/id/product_name`, `lscpu | head -20`, `free -m`, `lspci -nnk`, `lsusb`, `uname -r`.
2. What failed: `systemctl --failed`, `systemctl --user --failed`, `journalctl -b -p warning --no-pager | tail -80`, `coredumpctl list`, `systemd-analyze`, `systemd-analyze blame | head`.
3. Graphics: is the chip used (`lsmod | grep i915`, `ls /dev/dri`, and kwin in `journalctl --user -b`)? Or does the processor draw everything (llvmpipe)?
4. Memory and processor at rest:
   `curl -fsSLO https://raw.githubusercontent.com/LwkMoon/LwkOS/step-5-phone/scripts/light.py`, close every window, then `sleep 60; sudo python3 light.py rest 30`.
   Once with Lwk, and once after `lwk off buddy` (then `lwk on buddy`). In the test machine: 869 MB and 4.1 % with him, 579 MB and 0.2 % without. Under 900 MB and 5 % is the goal.
5. How fast the apps open: `python3 light.py apps foot lwkexplorer lwksettings lwkmonitor lwkstore lwkget lwkturn lwkpaper lwkplay lwkvault`.
6. Full power on the charger: `powerprofilesctl`, and `grep . /sys/devices/system/cpu/cpu0/cpufreq/{scaling_governor,energy_performance_preference,scaling_max_freq,cpuinfo_max_freq}`. On the charger nothing may hold it back, also when the power mode says saving. Then without the charger.
7. Battery: `upower -d`. The charge limit of 80 % has to be off.
8. Heat and fan under load for one minute: `cat /sys/class/thermal/thermal_zone*/temp` before and after `timeout 60 sh -c 'for i in 1 2 3 4; do while :; do :; done & done; wait'`.
9. Wi-Fi, Bluetooth, sound, microphone, camera: `nmcli dev`, `bluetoothctl show`, `wpctl status`, `ls /dev/video*`.

## Part 2: together with the person at the laptop

One thing at a time. Ask what they see and write it down.

1. Trackpad with two, three and four fingers, brightness keys, volume keys, Caps Lock.
2. FPS counter: turn it on in LwkSettings. How many pictures a second while moving a window, and while opening the launcher? The first version on this laptop had 58.
3. Dock, notch, menu bar, launcher, views, second desktop, wallpaper. Is anything cut off, blurry or slow?
4. Lwk: say hello, pet him, throw him, his menu, the tour. Known fault: he sometimes hops up and down at the end of the dock without stopping.
5. Lwk's ears: wake him by voice, teach him the voice, talk English and Urdu. He has to write Roman letters. Then his own voice: clear, soft, not too loud, and his name is said "Lowkey".
6. Lwk's brain: sign in with Claude Code or a free Gemini key (typed by the person, in his own window). Ask him something, then let him open an app. Do his Yes and No drop from the notch?
7. Close the lid for a minute and open it. Everything there again, Wi-Fi too? Do it three times.
8. The phone over Wi-Fi: link it, the six numbers for the screen, mirroring, swiping, typing, touchpad, files, notifications, calls. Known fault: if the phone cannot film its screen, nothing is said about it. Then look in `/run/user/1000/lwk-phone.log`.
9. LwkGet: a big file, and a video from YouTube. How fast, against the browser?
10. LwkStore: install one app. LwkPaper: open and change a PDF. LwkTurn: turn a picture into another kind. LwkVault: make one and open it.
11. The controller, if it is there: LwkPlay, and which kind it is (`lsusb`).
12. Printing, LocalSend and Google Drive, if there is time.

## The report

At the end write one text, short enough to copy:

- what works, in one line,
- **what is broken**, each with what you did, what happened, what should have happened, and the line from the log that belongs to it,
- the numbers of part 1: memory, processor, FPS, how fast the apps open, start-up time, heat,
- the exact names of the chips for graphics, Wi-Fi, Bluetooth and sound.

Show it to the person, and remind them to copy it out of the stick before they restart: in a mail or a message to themselves.
