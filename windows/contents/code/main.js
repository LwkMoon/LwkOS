// Picture in picture. Browsers open a small window for a video, which this
// puts into a corner. Any other window can be made small with a key.
//
// And new windows open above the dock, not behind it.

const NAME = /^(picture[ -]in[ -]picture|video pop-?out)$/i;
const GAP = 16;

// What a small window was like before.
const before = new Map();

function room(window) {
    return workspace.clientArea(KWin.MaximizeArea, window);
}

function put(window, x, y, width, height) {
    window.frameGeometry = { x: Math.round(x), y: Math.round(y), width: Math.round(width), height: Math.round(height) };
}

// Into the corner that is closest.
function settle(window) {
    const all = room(window), at = window.frameGeometry;
    const right = at.x + at.width / 2 > all.x + all.width / 2;
    const low = at.y + at.height / 2 > all.y + all.height / 2;
    put(window,
        right ? all.x + all.width - at.width - GAP : all.x + GAP,
        low ? all.y + all.height - at.height - GAP : all.y + GAP,
        at.width, at.height);
}

function shrink(window) {
    const old = window.frameGeometry;
    before.set(window.internalId.toString(), {
        x: old.x, y: old.y, width: old.width, height: old.height,
        above: window.keepAbove, desktops: window.desktops.slice(),
    });
    const all = room(window);
    const width = Math.min(old.width, Math.max(320, all.width * 0.28));
    const height = Math.min(old.height * width / old.width, all.height * 0.45);
    window.keepAbove = true;
    window.onAllDesktops = true;
    put(window, all.x + all.width - width - GAP, all.y + all.height - height - GAP, width, height);
}

function grow(window) {
    const id = window.internalId.toString(), old = before.get(id);
    before.delete(id);
    window.keepAbove = old.above;
    window.desktops = old.desktops;
    put(window, old.x, old.y, old.width, old.height);
}

function isSmall(window) {
    return before.has(window.internalId.toString());
}

// A window that fills the screen is told to make room for the dock while you are on another desktop. It only
// does so once it is seen again, and by then the dock is gone. Then it would stay too short.
function stretch(window) {
    if (!window.normalWindow || !window.resizeable || window.fullScreen || window.minimized || window.move || window.resize || isSmall(window)) {
        return;
    }
    const all = room(window), at = window.frameGeometry;
    if (at.x === all.x && at.y === all.y && at.width === all.width && at.height < all.height && at.height > all.height - 100) {
        put(window, all.x, all.y, all.width, all.height);
    }
}

function watch(window) {
    if (!window.normalWindow && !NAME.test(window.caption)) {
        return;
    }
    const look = () => {
        if (NAME.test(window.caption) && !isSmall(window)) {
            shrink(window);
        }
    };
    window.captionChanged.connect(look);
    // An app may take another size than it was asked for: a terminal only has whole lines.
    window.frameGeometryChanged.connect(old => {
        const now = window.frameGeometry;
        if (isSmall(window) && !window.move && !window.resize && (now.width !== old.width || now.height !== old.height)) {
            settle(window);
        }
        stretch(window);
        // One that is as wide as the screen sends the dock away, and then there is more room a moment later.
        if (now.width >= room(window).width - 2) {
            back.start();
        }
    });
    window.interactiveMoveResizeFinished.connect(() => {
        if (isSmall(window)) {
            settle(window);
        }
    });
    look();
}

// Only when it opens. Where you move it later is your business.
function clearDock(window) {
    const first = (workspace.screenOrder ?? workspace.screens)[0];
    if (!window.normalWindow || !window.moveable || window.transient || window.fullScreen || window.output !== first || isSmall(window)) {
        return;
    }
    // The room is without the dock already, because the dock keeps its space free.
    const all = room(window), at = window.frameGeometry, free = all.height;
    // One that is as wide as the screen wants all of it.
    if (at.width >= all.width - 20 || at.y + at.height <= all.y + free) {
        return;
    }
    const height = window.resizeable ? Math.min(at.height, Math.max(free, 400)) : at.height;
    put(window, at.x, all.y + Math.max(0, (free - height) / 2), at.width, height);
}

// The screen has less room than before: everything got larger, or another screen was unplugged.
// What sticks out comes back in.
function fit(window) {
    if (!window.normalWindow || !window.moveable || !window.resizeable || window.fullScreen || window.minimized || isSmall(window)) {
        return;
    }
    const all = room(window), at = window.frameGeometry;
    const width = Math.min(at.width, all.width), height = Math.min(at.height, all.height);
    const x = Math.min(Math.max(at.x, all.x), all.x + all.width - width), y = Math.min(Math.max(at.y, all.y), all.y + all.height - height);
    // One that fills the screen is taken care of already.
    if ((x !== at.x || y !== at.y || width !== at.width || height !== at.height) && at.width < all.width + 400) {
        put(window, x, y, width, height);
    }
}

// The bar and the dock take their places a moment later.
const later = new QTimer();
later.singleShot = true;
later.interval = 700;
later.timeout.connect(() => workspace.windowList().forEach(fit));
workspace.virtualScreenSizeChanged.connect(() => later.start());

// The same once more when everything has come to rest.
const back = new QTimer();
back.singleShot = true;
back.interval = 400;
back.timeout.connect(() => workspace.windowList().forEach(stretch));
workspace.currentDesktopChanged.connect(() => back.start());

workspace.windowList().forEach(watch);
workspace.windowAdded.connect(window => {
    watch(window);
    clearDock(window);
});
workspace.windowRemoved.connect(window => before.delete(window.internalId.toString()));

registerShortcut("LwkPictureInPicture", "Picture in picture for the window in front", "Meta+Shift+P", () => {
    const window = workspace.activeWindow;
    if (!window || !window.normalWindow || !window.moveable) {
        return;
    }
    if (isSmall(window)) {
        grow(window);
    } else {
        window.fullScreen = false;
        window.setMaximize(false, false);
        shrink(window);
    }
});
