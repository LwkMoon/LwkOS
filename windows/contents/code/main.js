// Picture in picture. Browsers open a small window for a video, which this
// puts into a corner. Any other window can be made small with a key.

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
    });
    window.interactiveMoveResizeFinished.connect(() => {
        if (isSmall(window)) {
            settle(window);
        }
    });
    look();
}

workspace.windowList().forEach(watch);
workspace.windowAdded.connect(watch);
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
