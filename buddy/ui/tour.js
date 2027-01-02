// He shows you around. Every switch, every key and every gesture has its stop here: tests/tour.test.js
// compares them with the desktop and fails if one is missing. All of it is written by hand, so it needs
// neither the internet nor a brain.
import { invoke } from './host.js';
import { line } from './lines.js';

/**
 * `at` is where he stands: dock, notch, left, right, or nothing. `quick` stops are in the short tour. `about` are
 * the words that find a stop when you ask him. `until` moves on by itself once you did it.
 */
const stop = (id, at, say, more = {}) => ({ id, at, say, about: [], switches: [], keys: [], ...more });

export const CHAPTERS = [
  { id: 'hello', name: 'Hello', icon: 'heart', stops: [
    stop('welcome', null, 'this is lwkos. moon built it, and i came with it.\npoke me for the next thing. right click me to stop.', { quick: true }),
    stop('moon', 'left', 'the moon up there is for everything about the system: all the switches, restart and shut down. what was open opens again after a restart. a switch turns that off.', { quick: true, about: ['moon', 'shut down', 'turn off the pc', 'restart', 'reboot', 'power off', 'log out', 'open again'], switches: ['again'] }),
    stop('stick', null, 'from a usb stick, what you change is gone after a restart. to keep me, open "install lwkos" in the launcher. it asks before it touches a disk.', { about: ['install lwkos', 'installer', 'install', 'usb', 'stick'] }),
  ] },
  { id: 'dock', name: 'Dock and launcher', icon: 'open', stops: [
    stop('dock', 'dock', 'the dock. click an app to open it, click it again to put it away. the icons swell under the mouse, and the dot under one means it\'s open.', { quick: true, about: ['dock', 'open an app', 'swell', 'dots'], switches: ['swell', 'labels', 'dots'] }),
    stop('aside', 'dock', 'a window that fills the screen gets all of it, and the dock steps aside. touch the lower edge and it\'s back. over full screen too, just not in games.', { about: ['dock in full screen', 'dock is gone', 'where is the dock', 'hide the dock', 'dock disappeared', 'maximize', 'maximise'], switches: ['aside', 'over_full'] }),
    stop('pin', 'dock', 'right click an app in the dock to keep it there or take it out. middle click opens one more window.', { about: ['pin', 'keep in dock', 'remove from dock', 'add to dock', 'new window'] }),
    stop('launcher', 'dock', 'tap the windows key. that\'s the launcher. type and press enter. it opens apps, does sums, and knows your projects.', { quick: true, about: ['launcher', 'find an app', 'search', 'start menu', 'calculator', 'sum', 'project'], switches: ['find_projects'], keys: ['Windows + Space'] }),
    stop('downloads', 'dock', 'the last thing in the dock is your downloads, sorted by kind. drag one out, or click it to open it.', { about: ['download', 'stack'], switches: ['downloads'] }),
    stop('hover', 'dock', 'rest the mouse on an app that\'s open and its windows come up. pick one, or close it right there.', { quick: true, about: ['windows of an app', 'close from the dock', 'hover the dock', 'which window'], switches: ['peek'] }),
    stop('clock', 'dock', 'you can have a clock in the dock too. it\'s a switch.', { about: ['clock in the dock'], switches: ['clock'] }),
  ] },
  { id: 'bar', name: 'Menu bar', icon: 'gear', stops: [
    stop('bar', 'right', 'the menu bar. click the right side for wi-fi, bluetooth, sound, brightness, night light and your second screen.', { quick: true, about: ['menu bar', 'control center', 'control centre', 'wifi', 'wi-fi', 'bluetooth', 'internet', 'connect', 'brightness', 'headphones'], switches: ['top_bar'] }),
    stop('apps', 'right', 'every app has its own volume in there. so the game can be quiet while your music isn\'t.', { about: ['volume of', 'volume for', 'each app', 'mixer'] }),
    stop('shows', 'right', 'what the bar shows is up to you: the title of the window, the date, seconds, battery percent, am and pm, and the icons of apps like discord.', { about: ['seconds', 'date', 'percent', 'tray', 'window title'], switches: ['title', 'date', 'percent', 'seconds', 'twelve', 'tray'] }),
    stop('watch', 'right', 'when a gold light shows up there, something is using your camera or your microphone. click it and you see who.', { about: ['camera', 'microphone', 'gold light', 'spy', 'listening'], switches: ['watch'] }),
    stop('lock', 'right', 'going away? control, windows key and q locks the pc. after ten minutes without you the screen goes dark by itself, never during a video. a switch turns the password off.', { about: ['lock', 'lock the pc', 'lock screen', 'password', 'screen goes dark', 'screen turns off'], switches: ['lock'], keys: ['Control + Windows + Q'] }),
    stop('power', 'right', 'on battery, power has three steps: quiet, normal and fast. on the charger i always give everything, and the fan may get loud. click it in the panel on the right, and a switch turns the full power off.', { about: ['save battery', 'battery saver', 'power mode', 'performance mode', 'battery last longer', 'full power', 'loud fan'], switches: ['full'] }),
    stop('care', null, 'plugged in most of the day? lwksettings can stop charging at 80 percent, so your battery stays good for longer. not every laptop lets me do that.', { about: ['battery health', 'charge limit', 'stop charging', 'charge to 80', 'battery care', 'always plugged in'] }),
    stop('night', 'right', 'night light makes the screen warm in the evening. it\'s off until you want it. evening means seven to six, unless you change it.', { about: ['night light', 'warm', 'blue light', 'eyes'] }),
    stop('screens', 'right', 'plug in a tv or a second screen and pick there: side by side, the same picture, or just one of them.', { about: ['second screen', 'tv', 'monitor', 'hdmi', 'projector', 'external'] }),
  ] },
  { id: 'notch', name: 'Notch', icon: 'week', stops: [
    stop('notch', 'notch', 'my favorite spot. put the mouse on the notch up there and it opens.', { quick: true, about: ['notch', 'island'], switches: ['notch'], until: 'notch' }),
    stop('pads', null, 'plug in a controller, or connect it with bluetooth, and the notch says which one it is. playstation, xbox, switch and most others just work.', { about: ['controller', 'gamepad', 'joystick', 'xbox', 'playstation'], switches: ['pads'] }),
    stop('phone', 'notch', 'your android phone fits in here too. its messages drop from the notch and you answer them right there. it rings when it\'s lost, and takes files and what you copied. link it in lwksettings, under phone.', { about: ['phone', 'android phone', 'kde connect', 'whatsapp on the pc', 'text messages', 'find my phone', 'send a file to my phone', 'link my phone'], switches: ['phone'] }),
    stop('mirror', 'notch', 'its screen opens in a window, and your mouse and keyboard work in it. click, swipe, type. right click goes back. say "show my phone", with a cable or over wi-fi.', { about: ['mirror my phone', 'screen mirroring', 'phone screen', 'control my phone', 'scrcpy', 'cast'] }),
    stop('play', null, 'all your games are on one shelf in lwkplay: steam, minecraft, epic, gog and windows ones. the last one is on top, so you just go on. a windows game can be added by hand.', { about: ['lwkplay', 'game library', 'my games', 'steam', 'minecraft', 'epic games', 'gog'] }),
    stop('gaming', null, 'game mode comes by itself when a game fills the screen: messages wait, the screen stays on, and the pc gives all it has. afterwards everything is like before.', { about: ['game mode', 'gaming mode', 'faster games'], switches: ['gaming'] }),
    stop('fps', null, 'gaming? turn on fps in games, and the notch shows how smooth it runs. the line dips when it stutters. it\'s off at first, and it never touches the game.', { about: ['fps', 'frames per second', 'frame rate', 'game is laggy', 'stutter'], switches: ['fps'] }),
    stop('music', 'notch', 'it shows what\'s playing, with the cover and moving bars. covers come from the internet, and there\'s a switch if you don\'t want that.', { about: ['cover', 'album', 'music in the notch'], switches: ['wave', 'covers'] }),
    stop('notices', 'notch', 'notifications drop out of it and wait in their tab. with do not disturb they wait quietly.', { about: ['notification', 'do not disturb', 'dnd', 'quiet'], switches: ['notices', 'quiet', 'pops'] }),
    stop('timer', 'notch', 'there\'s a calendar in there, and a timer for when you should be working.', { about: ['calendar in the notch', 'timer', 'pomodoro'] }),
    stop('clips', 'notch', 'everything you copied is in the notch. click one to have it back. passwords from a password manager are skipped, and it\'s all gone after a restart.', { quick: true, about: ['clipboard', 'copied', 'copy history', 'paste something old'], switches: ['clipboard'] }),
    stop('shelf', 'notch', 'drag files onto the notch and they stay on a shelf. drag them out again in another window.', { about: ['shelf', 'hold files', 'airdrop'], switches: ['files'] }),
    stop('today', 'notch', 'type a city and it shows the weather. type your github name and it shows your whole year in your color, and says when a build is done. it asks nobody before you do.', { about: ['weather', 'forecast', 'github', 'build', 'contribution', 'celsius', 'fahrenheit'], switches: ['today', 'builds', 'fahrenheit'] }),
    stop('hidden', 'notch', 'if it\'s in your way, it can hide while a window is under it.', { about: ['hide the notch', 'in the way'], switches: ['auto_hide'] }),
  ] },
  { id: 'keys', name: 'Keys', icon: 'drive', stops: [
    stop('command', null, 'the windows key is command, like on a mac. with it, c copies, v pastes, x cuts, z takes it back. in the terminal too. nothing here ever needs alt.', { quick: true, about: ['copy', 'paste', 'undo', 'command key', 'windows key', 'alt', 'shortcut', 'keys'], switches: ['mac_keys'], keys: ['Windows + C, V, X, Z'] }),
    stop('switching', null, 'windows key and tab goes to another app. windows key and the key under escape goes through the windows of this one.', { about: ['switch app', 'switch between', 'alt tab', 'other window', 'change app'], keys: ['Windows + Tab', 'Windows + `'] }),
    stop('closing', null, 'windows key with w closes a window, with q the whole app. m puts it away, h hides the app.', { quick: true, about: ['close', 'quit', 'minimize', 'minimise', 'hide a window', 'hide an app'], keys: ['Windows + W, Q', 'Windows + M, H'] }),
    stop('emoji', null, 'control, windows key and space: emoji. type what you feel. there are symbols in there too.', { about: ['emoji', 'symbol', 'smiley', 'special character'], keys: ['Control + Windows + Space'] }),
  ] },
  { id: 'fingers', name: 'Three fingers', icon: 'pocket', stops: [
    stop('glance', null, 'put three fingers on the touchpad and push up. all your windows at once. push down and it\'s only the ones of this app.', { quick: true, about: ['three fingers', 'gesture', 'touchpad', 'trackpad', 'all windows', 'all my windows', 'mission control', 'overview'], gestures: ['up', 'down'] }),
    stop('desktops', null, 'three fingers sideways goes to the next desktop. control, the windows key and an arrow do the same.', { quick: true, about: ['desktop', 'space', 'workspace', 'virtual'], gestures: ['left', 'right'], keys: ['Control + Windows + left, right'] }),
    stop('corners', null, 'if you like, the lower corners of the screen show all windows too. that one is off at first.', { about: ['corner'], switches: ['corners'] }),
  ] },
  { id: 'windows', name: 'Windows', icon: 'card', stops: [
    stop('halves', null, 'drag a window against the edge and it takes half of the screen. a corner makes it a quarter. control, shift, windows key and the arrows do it too.', { quick: true, about: ['half', 'snap', 'split', 'side by side', 'two windows', 'quarter'], switches: ['snap'], keys: ['Control + Shift + Windows + arrows'] }),
    stop('full', null, 'control, windows key and f fills the whole screen. the same keys bring it back.', { about: ['full screen', 'fullscreen', 'maximize', 'maximise', 'fill the screen'], keys: ['Control + Windows + F'] }),
    stop('pip', null, 'watching something? windows key, shift and p makes that window small and keeps it in a corner over everything else.', { about: ['picture in picture', 'small video', 'video in the corner', 'pip', 'on top'], switches: ['pip'], keys: ['Windows + Shift + P'] }),
    stop('stage', null, 'stage manager keeps one app in the middle and the others small on the left. it\'s off at first, because not everybody likes it. i kinda do.', { about: ['stage manager', 'stage', 'focus on one app'], switches: ['stage'] }),
    stop('buttons', null, 'close, put away and fill the screen are on the left of a window, like on a mac. there\'s a switch if your hands disagree.', { about: ['window buttons', 'close button', 'buttons on the right'], switches: ['buttons_left'] }),
  ] },
  { id: 'screen', name: 'From the screen', icon: 'look', stops: [
    stop('shots', null, 'windows key, shift and 3 takes a picture of everything. 4 of a part you drag. you can copy it as well as save it.', { quick: true, about: ['screenshot', 'picture of the screen', 'print screen', 'snip', 'capture'], switches: ['shot_copy'], keys: ['Windows + Shift + 3, 4'] }),
    stop('film', null, 'with 5 you get buttons. from there you record your screen, with sound if you like. the same keys stop it. it lands in videos, recordings.', { about: ['record', 'film my screen', 'screen recording', 'video of my screen'], keys: ['Windows + Shift + 5'] }),
    stop('color', null, '6 is for colors. click anywhere and you have its code.', { about: ['color', 'colour', 'hex', 'pipette', 'eyedropper'], keys: ['Windows + Shift + 6'] }),
    stop('text', null, 'and 7 reads. drag over any picture or video and the words in it are copied. it happens on this pc, nothing is sent.', { quick: true, about: ['text from', 'copy text', 'ocr', 'text in a picture', 'words in a picture'], keys: ['Windows + Shift + 7'] }),
  ] },
  { id: 'look', name: 'How it looks', icon: 'spark', stops: [
    stop('cards', null, 'the cards on the wallpaper: time and weather, a calendar, the music and the battery. each one has a switch, and they can sit on the right.', { about: ['widget', 'card', 'calendar on the desktop', 'battery on the desktop'], switches: ['day', 'calendar', 'music', 'battery', 'cards_right'] }),
    stop('glass', 'left', 'the glass bends what\'s behind it. in the switches you can make it frosted or solid. solid is the lightest for an old laptop.', { about: ['glass', 'transparent', 'blur', 'faster'], switches: ['cursor_light'] }),
    stop('wallpaper', 'left', 'the wallpaper is in the switches too. yours, or the eclipse with its halo and stars.', { about: ['wallpaper', 'background', 'eclipse', 'halo', 'stars'], switches: ['halo', 'stars'] }),
    stop('alive', 'left', 'the wallpaper can live. stars twinkle, gold dust drifts, or a video of yours plays. it stands still on battery, so it never costs you any.', { about: ['living wallpaper', 'live wallpaper', 'video wallpaper', 'moving'], switches: ['live'] }),
    stop('colors', 'left', 'everything can have your color, me not. lwksettings, look. there you also keep your own looks and go from one to another with a click.', { about: ['color', 'colour', 'theme', 'accent', 'looks'] }),
    stop('icons', 'left', 'the icons of apps are as their makers drew them. if you want them all to match, there is a set in gold and cream. that\'s in lwksettings, look.', { about: ['icons', 'icon', 'matching'] }),
    stop('sounds', null, 'lwkos has its own little sounds. nobody else has them. one switch turns them all off.', { about: ['sounds', 'beep', 'noise'], switches: ['sounds'] }),
  ] },
  { id: 'me', name: 'Me', icon: 'talk', stops: [
    stop('me', null, 'and then there\'s me. double click me to talk, pet me, throw me, dress me up. control, windows key and b calls me over.', { quick: true, about: ['call you', 'talk to you', 'find you', 'where are you'], switches: ['buddy'], keys: ['Control + Windows + B'] }),
    stop('brain', null, 'to really talk i need a brain. gemini is free, claude code is smarter and uses your own plan. you can swap them whenever you like.', { about: ['brain', 'gemini', 'claude', 'smarter', 'api key', 'openrouter', 'ollama'] }),
    stop('offline', null, 'no internet? i can keep a small brain on this pc. it\'s free, private, slower and not as clever. it takes over by itself. habits and settings, his brain.', { about: ['offline', 'no internet', 'without internet', 'local ai', 'small brain'] }),
    stop('voice', null, 'you can also just talk. windows key, shift and space, or say words you picked yourself and i wake up. i can learn urdu and hindi too, and get sharper ears. both are small downloads in my settings.', { quick: true, about: ['voice', 'talk out loud', 'roman urdu', 'hinglish', 'understand urdu', 'speak', 'say something', 'wake you', 'wake word', 'hey buddy'], keys: ['Windows + Shift + Space'] }),
    stop('live', null, 'live mode: i listen the whole time, see the one window you pick, and do things while you keep talking. it needs the free gemini key. the notch glows red, and one click there ends it.', { about: ['live mode', 'live', 'go live', 'listen all the time', 'watch my screen', 'see my screen'] }),
    stop('mine', null, 'read me five sentences and i know your voice. then i listen to nobody else, and when i ask something you can just say yes. habits and settings, talk out loud, my voice.', { about: ['my voice', 'voice id', 'recognize me', 'only me', 'say yes', 'somebody else'] }),
    stop('aloud', null, 'i can talk out loud too. it\'s off at first. you pick which voice, how high and how loud. habits and settings, talk out loud, his voice.', { about: ['your voice', 'speak to me', 'say it out loud', 'read your answer'] }),
    stop('hands', null, 'without a brain i still open apps, find files, change the volume and flip any switch. try: turn on stage manager.', { quick: true, about: ['what can you do', 'control my pc', 'open apps'] }),
    stop('access', null, 'you decide what i may do. see your screen, use your apps, or nothing. i ask every time, or once and then i just do it for five minutes, or never.', { quick: true, about: ['permission', 'access', 'use my apps', 'use my pc', 'click for me', 'do it for me', 'my files', 'private', 'privacy', 'what you may do', 'ask me every time'] }),
    stop('grab', null, 'the edge of the screen glows while i use your apps. grab the mouse and i stop. passwords are yours to type, and i always ask before paying or deleting.', { about: ['stop you', 'screen glows', 'glowing edge', 'password'] }),
    stop('asks', null, 'when i need a yes, it drops out of the notch in the middle, wherever i am. the notch also shows when i listen, think or work in an app.', { quick: true, about: ['notch card', 'yes or no', 'where do you ask', 'what are you doing'] }),
    stop('see', null, 'stuck on something? ask me "explain this" or "what\'s the best move here" and i look at your screen once. only when you ask.', { about: ['see my screen', 'look at my screen', 'homework', 'explain this', 'what do you see'] }),
    stop('write', null, 'tell me "send ali a message on whatsapp saying hello" or "email my professor that i\'m sick". i write it, you see it, i send it from your own app. if you\'re busy, i do it on the second desktop.', { quick: true, about: ['whatsapp', 'message', 'email', 'gmail', 'discord', 'instagram', 'write for me', 'send a message', 'post'] }),
    stop('prompts', null, 'i don\'t write code. i think it through with you, and then claude gets a real prompt from me, not three words. say "prompt claude to build a website".', { about: ['prompt', 'write code', 'build a website', 'chatgpt', 'brainstorm'] }),
    stop('web', null, 'need the best deal or the cheapest flight? ask me. i look on the web with claude code, compare, and bring links. booking and paying stay yours.', { about: ['deal', 'flight', 'cheapest', 'web search', 'search the web', 'research', 'price'] }),
    stop('files', 'dock', 'your files live in lwkexplorer, first thing in the dock. tabs, two sides, zip files, all in there. sticks show up by themselves. right click one to eject it.', { quick: true, about: ['folder', 'my files', 'file manager', 'finder', 'lwkexplorer', 'explorer', 'usb stick', 'eject', 'zip file'] }),
    stop('peek', null, 'in there, space shows a file without opening it. windows key and i tells you all about it. windows key and backspace puts it in the trash, and the trash can put it back.', { about: ['trash', 'recycle bin', 'deleted', 'quick look', 'delete a file'] }),
    stop('inside', null, 'can\'t remember what you called a file? type a few words from it in the search of lwkexplorer and press enter. i mean words inside it. letters, sheets, pdfs, all of it.', { about: ['search', 'find a file', 'search in files', 'words in a file', 'inside files'] }),
    stop('store', 'dock', 'lwkstore has thousands of apps. discord, spotify, all of it. one click gets one, one click removes it. type a name in the launcher and if it isn\'t here, it looks there.', { quick: true, about: ['app store', 'lwkstore', 'install an app', 'get an app', 'new app', 'remove an app', 'uninstall', 'update apps'] }),
    stop('tools', 'dock', 'writing code? the store has developer tools as one app. git, rust, node, python and c all at once, one click. vs code is right next to it.', { about: ['developer', 'git', 'rust', 'node', 'python', 'npm', 'compiler', 'programming', 'coding setup'] }),
    stop('monitor', null, 'control, shift and escape open lwkmonitor. it shows live what every app uses. pick one to end it, force it when it hangs, or pause it.', { about: ['task manager', 'lwkmonitor', 'end an app', 'kill an app', 'app hangs', 'app is frozen', 'what uses my memory', 'activity monitor'], keys: ['Control + Shift + Escape'] }),
    stop('past', null, 'lwkmonitor also has a history: your battery, your internet and how well the pc slept, for up to a month. it stays on this pc, and a switch turns it off.', { about: ['battery history', 'how much internet', 'data used', 'battery yesterday', 'how long did it sleep', 'sleep used battery'], switches: ['history'] }),
    stop('outfits', null, 'right click me, then outfits and pets. some you earn by doing things together. and i could have a cat. just saying.', { about: ['outfit', 'clothes', 'pet', 'cat', 'dress you'] }),
    stop('shortcuts', null, 'you can build shortcuts with me. "work mode" opens your apps, turns on do not disturb and starts the timer. or tell me "watch me" and show it once.', { about: ['shortcut', 'automation', 'automate', 'routine', 'work mode', 'teach you'] }),
    stop('translate', null, 'mark some text anywhere, then windows key, shift and 8. i translate it and copy the answer. for that i need a brain.', { about: ['translate', 'language', 'urdu', 'hindi'], keys: ['Windows + Shift + 8'] }),
    stop('dictate', null, 'windows key, shift and 9, and i type what you say, into the app in front. it stays on this pc.', { about: ['dictate', 'dictation', 'type with my voice', 'voice typing', 'speech to text'], keys: ['Windows + Shift + 9'] }),
    stop('brief', null, 'once a day i tell you the weather and what you wanted to remember. ask "what\'s today" to hear it again. it\'s a switch in my settings.', { about: ['brief', 'today look', 'my day'] }),
    stop('checkup', null, 'pc slow or acting weird? ask me why. i check memory, heat, disk, internet and crashes, and say it in normal words. i change nothing.', { about: ['slow', 'fix my pc', 'broken', 'something is wrong', 'laggy'] }),
    stop('extras', null, 'i also do reminders, focus time, study questions, research trips and postcards. right click me, it\'s all in there.', { about: ['remind', 'focus time', 'study', 'quiz', 'trip', 'postcard'] }),
  ] },
  { id: 'end', name: 'Switches, and what is missing', icon: 'gear', stops: [
    stop('switches', 'left', 'almost everything i showed you can be turned off. click the moon, then switches for the quick ones, or settings for everything.', { quick: true, about: ['turn off', 'disable', 'switches', 'options'] }),
    stop('settings', 'dock', 'lwksettings has it all in one window, with a search. your own wallpaper, how the trackpad scrolls, more languages for the keyboard, when the night light comes, the time zone, and what is inside this pc.', { about: ['settings', 'preferences', 'control panel', 'trackpad speed', 'time zone', 'mouse speed', 'scroll the other way'] }),
    stop('easier', null, 'to see better: control, windows key and plus makes the screen larger around the cursor. minus and zero go back. if things that move bother you, a switch makes it all stand still.', { about: ['magnifier', 'zoom', 'see better', 'dizzy', 'accessibility', 'larger text'], keys: ['Control + Windows + =', 'Control + Windows + -, 0'], switches: ['calm'] }),
    stop('size', null, 'everything too small? lwksettings, screen, size of everything. and if you don\'t want to read: mark some text, then windows key, shift and 0. a robot voice reads it to you.', { about: ['too small', 'bigger text', 'font size', 'scale', 'read aloud', 'read it to me', 'read this out loud'], keys: ['Windows + Shift + 0'] }),
    stop('languages', null, 'you can type in more than one language. add urdu or hindi in the settings, then control, windows key and k goes to the next one.', { about: ['keyboard language', 'layout', 'urdu', 'hindi', 'type in'], keys: ['Control + Windows + K'] }),
    stop('repair', null, 'if lwkos ever won\'t start: hold escape while the pc turns on and pick repair lwkos. it finishes broken updates, makes room, or takes you back. your files stay.', { about: ['repair', 'rescue', 'will not start', 'won\'t start', 'black screen', 'broken', 'recovery'] }),
    stop('updates', null, 'updates are in lwksettings. i never install one by myself. before each, lwkos keeps a copy of the system, and you can go back to it. your files stay.', { about: ['update', 'upgrade', 'undo an update', 'go back to an older', 'snapshot'] }),
    stop('exe', null, 'double click an exe file and i mean it: many windows programs open here. the first one fetches wine, about a gigabyte. appimages and deb packages open too. i always ask first.', { about: ['exe', 'msi', 'windows app', 'windows program', 'wine', 'appimage', 'deb file'] }),
    stop('printers', null, 'printers are found by themselves, and every app can use them. lwksettings has a page where you pick one and print a test.', { about: ['printer', 'print something', 'paper'] }),
    stop('older', null, 'saved over something? right click it in lwkexplorer and pick older versions. every six hours i keep how your files were, for a week. you pick how often in lwksettings. same disk, so it\'s no backup.', { about: ['older version', 'file history', 'saved over', 'previous version', 'deleted a file'] }),
    stop('get', null, 'lwkget downloads anything. paste a link: a file, a youtube video, a song, a reel, a torrent, or a page with pictures. or copy a link and tell me: download this.', { about: ['download a video', 'download manager', 'youtube', 'instagram', 'mp3', 'torrent', 'magnet', 'lwkget', 'prism'] }),
    stop('offer', null, 'copy the link of a video and the notch can ask if you want it. one click, and lwkget has it. off at first, the switch is in lwksettings under notch. dropping a link on the notch always works.', { about: ['copied link', 'clipboard monitor', 'ask to download'], switches: ['offer'] }),
    stop('near', null, 'send a file to a phone or a pc in the same wi-fi: right click it, then send near you. they need the free app localsend. to get files here, turn it on in the settings of lwkget.', { about: ['airdrop', 'localsend', 'send a file to another pc', 'nearby', 'share in the wifi'] }),
    stop('getbrowser', null, 'lwkget can catch the downloads of your browser, and put a button on every video. turn it on in its settings. hold shift while you click, and the browser does it itself.', { about: ['browser button', 'extension', 'catch downloads'] }),
    stop('ring', null, 'drag some files and hold control: a ring opens at the mouse with everything they can become. let go on jpg, mp3, pdf, smaller, whatever you need. the old files stay as they are.', { about: ['convert', 'converter', 'heic', 'jpg', 'make it smaller', 'compress a video', 'ring', 'filee', 'another format'], switches: ['ring'] }),
    stop('turn', null, 'lwkturn is the same in a window, with more to choose: size, quality, only a part of it. it can also look after a folder, so every new picture in there becomes a jpg by itself.', { about: ['lwkturn', 'resize pictures', 'watch a folder', 'presets', 'quality'] }),
    stop('paper', null, 'pdfs open in lwkpaper. change the words, move pictures, mark things, fill in forms, sign with the touchpad, sort the pages. black out really deletes what is under it. nothing leaves this pc, unless you ask me about one.', { about: ['pdf', 'sign a pdf', 'edit a pdf', 'merge pdf', 'fill in a form', 'signature', 'lwkpaper', 'pdfgear', 'scan', 'watermark'] }),
    stop('vault', null, 'lwkvault keeps your passwords and codes in one encrypted file. it makes good ones, and brings yours over from a browser. i never look in there.', { about: ['password', 'passwords', 'vault', 'password manager', '2fa', 'codes'] }),
    stop('drive', null, 'your google drive can be a folder here. lwksettings, google drive, shows how, step by step. you sign in with google itself, i never see that password.', { about: ['google drive', 'drive', 'cloud'] }),
    stop('may', null, 'every app from the store lives in a box of its own. in lwksettings, under privacy, you see what each may use: the internet, sound, your files. take away what you don\'t like.', { about: ['permission', 'permissions', 'allowed to', 'app may'] }),
    stop('backups', null, 'plug in a stick or a disk and pick it in lwksettings, under backups. then your files are copied there every day, or as often as you pick. older versions stay, and you can look into them like folders.', { about: ['backup', 'back up', 'time machine', 'lost file', 'get a file back'] }),
    stop('apk', null, 'double click an apk file, and the android app gets a window here. the first one fetches android, about a gigabyte. it sees none of your files. apps made only for phone processors can\'t run.', { about: ['apk', 'android app', 'waydroid'] }),
    stop('space', null, 'when the disk gets full, lwksettings shows what takes up the room, and what can go. old installers, the trash, your largest files. nothing goes before you say so.', { about: ['disk is full', 'disk space', 'free up', 'clean up', 'storage', 'empty the trash', 'large files'] }),
    stop('missing', null, 'to be honest: not every windows or android app works, and some games and bank apps never will. if one fails, it is not you. tell me, and we look for another way.', { quick: true, about: ['game', 'bank app'] }),
    stop('done', null, 'that\'s all of it. "show me around" in my menu opens any part again. or just ask me how something works.', { quick: true }),
  ] },
];

export const STOPS = CHAPTERS.flatMap((c) => c.stops.map((s) => ({ ...s, chapter: c.id })));
const known = new Map(STOPS.map((s) => [s.id, s]));

/** The stops of a tour: 'quick', 'all', 'new', or a chapter. */
export function route(kind, seen = []) {
  if (kind === 'quick') return STOPS.filter((s) => s.quick);
  if (kind === 'new') return STOPS.filter((s) => !seen.includes(s.id));
  if (kind === 'all') return STOPS;
  return STOPS.filter((s) => s.chapter === kind);
}

const plain = (t) => ` ${t.toLowerCase().replace(/[^a-z0-9 -]+/g, ' ').replace(/\s+/g, ' ').trim()} `;

/** "how do i take a screenshot": the stop that tells it, or null when it is about something else. */
export function answer(text) {
  const t = plain(text), m = t.match(/^ (?:hey |ok |so |lwk |buddy )*(?:how (?:do|can|would|could|does)(?: i| you| we| one)?|how to|where(?: is| are| s| do i find| can i find| did)|what (?:is|are|does)|what s|show me(?: how to)?|explain|can i|is there(?: a way to)?|which keys?) (.+)$/);
  if (!m) return null;
  let best = null, score = 0;
  for (const s of STOPS) for (const a of s.about) {
    // "tabs" is about a tab, but "table" is not.
    if (new RegExp(` ${a}(?:s|es|ing)? `).test(` ${m[1]}`) && a.length > score) { best = s; score = a.length; }
  }
  // A long question that only happens to contain one of the words is for his brain.
  return best && m[1].trim().split(' ').length <= 9 ? best : null;
}

/** The others are functions, because they are all made at the same time. */
export function createTour({ buddy, speech, talk, settings, menu, save, guide = () => {} }) {
  let stops = [], at = -1, words = '', from = null, clock = Date.now(), since = 0, sent = false;
  const seen = () => (settings.tour ??= { seen: [] }).seen;

  const k = () => buddy.k;
  /** Where on the floor he stands for this one. */
  function place(where) {
    const w = buddy.monitor().work, n = buddy.world.notch, d = buddy.dock;
    if (where === 'dock' && d) return d.x + d.w * 0.5;
    if (where === 'notch' && n) return n.x + n.w / 2;
    if (where === 'left') return w.x + 110 * k();
    if (where === 'right') return w.x + w.w - 130 * k();
    return null;
  }

  function walk(where) {
    const x = place(where);
    if (x === null || buddy.stay || Math.abs(x - buddy.x) < 60 * k() || !['idle', 'walk'].includes(buddy.state)) return;
    buddy.goal = { x, floor: true, run: true };
    buddy.go('walk');
  }

  function go(i) {
    at = i; since = clock; sent = false;
    if (i >= stops.length) return end(line('tourDone'));
    const s = stops[i];
    words = s.say;
    from = { pokes: buddy.today.pokes, notch: buddy.world.notch?.h ?? 0 };
    walk(s.at);
    speech.clear();
  }

  function end(text = null) {
    stops = []; at = -1; words = '';
    buddy.meeting = false;
    delete settings.tour?.at;
    save();
    speech.clear();
    if (text) { speech.say(text); speech.slow = true; }
  }

  const tour = {
    get on() { return at >= 0; },
    get fresh() { return STOPS.filter((s) => !seen().includes(s.id)).length; },

    start(kind = 'quick', skip = 0) {
      stops = route(kind, seen());
      if (!stops.length) return;
      talk.end();
      buddy.settle();
      buddy.meeting = true;
      settings.tour.at = { kind };
      go(Math.min(skip, stops.length - 1));
      save();
    },

    stop() { if (tour.on) end(line('tourStop')); },

    chose(kind, value) {
      if (kind !== 'tour') return false;
      if (value === 'stop') tour.stop(); else tour.start(value);
      return true;
    },

    /** Typed or said to him. */
    local(text) {
      if (/^(?:please )?(?:show me around|give me (?:a|the) tour|start the tour|(?:a |the )?tour)(?: please)?[.!?]*$/i.test(text.trim())) { setTimeout(guide, 60); return line('tourGo'); }
      const s = answer(text);
      return s && s.say.replace(/\npoke me.*$/, '');
    },

    tick(now = Date.now()) {
      clock = now;
      if (!tour.on) return;
      const s = stops[at], busy = talk.open || !!menu().screen;
      if (busy || !['idle', 'walk'].includes(buddy.state)) return;
      const next = buddy.today.pokes > from.pokes;
      // A second after it opened, so you get to see it.
      if (s.until === 'notch' && (buddy.world.notch?.h ?? 0) > from.notch * 1.8 && now - since > 3000) { if (!sent) { sent = true; since = now; speech.say(line('tourYes'), true); return; } }
      if (sent && now - since > 2500) { seen().push(s.id); return go(at + 1); }
      if (next) {
        if (!seen().includes(s.id)) seen().push(s.id);
        save();
        return go(at + 1);
      }
      if (!sent && buddy.state === 'idle' && !speech.active) {
        speech.say(stops.length > 1 ? `${words}\n(${at + 1} of ${stops.length})` : words, true);
        speech.slow = true;
      }
      // You went to do something else. It goes on another day.
      if (now - since > 4 * 60_000) end(line('tourLater'));
    },

    /** Offered once, after you two met, and again when there is something new. */
    offer() { return !seen().length ? 'tourAsk' : tour.fresh ? 'tourNew' : null; },

    pages: {
      tour: (_, __, { row, group, note, act }) => {
        const left = tour.fresh, all = STOPS.length;
        return ['Show me around', [
          tour.on ? group(row('bye', 'Stop the tour', act('tour:stop'))) : null,
          group(row('book', 'The guide', act('guide'), { side: 'with a search' })),
          group(
            row('go', 'The quick tour', act('tour:quick'), { side: `${route('quick').length} stops` }),
            row('book', 'Everything', act('tour:all'), { side: `${all} stops` }),
            left && left < all ? row('spark', 'Only what I have not seen', act('tour:new'), { side: String(left) }) : null),
          group(...CHAPTERS.map((c) => {
            const done = c.stops.filter((s) => seen().includes(s.id)).length;
            return row(c.icon, c.name, act(`tour:${c.id}`), { side: done === c.stops.length ? 'seen' : `${done}/${c.stops.length}` });
          })),
          note('Poke him for the next stop. You can also just ask him: how do I record my screen?')]];
      },
    },
  };
  return tour;
}

export const find = (id) => known.get(id) ?? null;
