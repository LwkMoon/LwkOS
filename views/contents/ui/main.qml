// All windows at a glance. Three fingers up show every window and the
// desktops, three fingers down the windows of the app in front.

import QtQuick
import org.kde.kwin

SceneEffect {
    id: root

    /// Only the windows of one app. Empty for all.
    property string app: ""
    /// 0: windows lie where they are. 1: all are spread out.
    property real amount: 0
    property bool open: false
    readonly property int time: root.configuration.Calm === true ? 0 : 260
    // The colors that were picked in the settings.
    readonly property color gold: root.configuration.Gold || "#e9a23d"
    readonly property color amber: root.configuration.Amber || "#f4c877"
    readonly property color cream: root.configuration.Cream || "#ffe3b0"

    function thin(ink, much) {
        return Qt.rgba(ink.r, ink.g, ink.b, much);
    }

    function show(only) {
        const front = Workspace.activeWindow;
        if (only && !front) {
            return;
        }
        app = only ? String(front.resourceClass) : "";
        visible = true;
    }

    function finish(on) {
        open = on;
        leads = false;
        glide.to = on ? 1 : 0;
        glide.restart();
    }

    function toggle(only) {
        if (open) {
            finish(false);
        } else {
            show(only);
            finish(visible);
        }
    }

    /// The fingers lead, until they let go.
    function follow(only, progress) {
        if (open || progress <= 0) {
            return;
        }
        glide.stop();
        show(only);
        wanted = Math.min(1, progress);
        if (time > 0) {
            leads = true;
        } else {
            amount = wanted;
        }
    }

    /// Where the fingers are. Many trackpads tell it only a few times a second with three of them, so the windows
    /// do not jump there, but run after them with every picture.
    property real wanted: 0
    property bool leads: false
    FrameAnimation {
        running: root.leads
        // The first picture takes longer. It must not become a jump.
        onTriggered: root.amount += (root.wanted - root.amount) * (1 - Math.exp(-16 * Math.min(frameTime, 0.034)))
    }

    function letGo(only, enough) {
        if (!open) {
            if (enough) {
                show(only);
            }
            finish(enough && visible);
        }
    }

    NumberAnimation {
        id: glide
        target: root
        property: "amount"
        // What is almost there does not need the whole time.
        duration: root.time * (0.4 + 0.6 * Math.abs(to - root.amount))
        easing.type: Easing.OutCubic
        onFinished: {
            if (!root.open) {
                root.visible = false;
            }
        }
    }

    SwipeGestureHandler {
        direction: SwipeGestureHandler.Direction.Up
        fingerCount: 3
        onProgressChanged: root.follow(false, progress)
        onActivated: root.letGo(false, true)
        onCancelled: root.letGo(false, false)
    }
    SwipeGestureHandler {
        direction: SwipeGestureHandler.Direction.Down
        fingerCount: 3
        onProgressChanged: root.follow(true, progress)
        onActivated: root.open ? root.finish(false) : root.letGo(true, true)
        onCancelled: root.letGo(true, false)
    }
    ShortcutHandler {
        name: "LwkViews All Windows"
        text: "Show all windows"
        sequence: "Ctrl+Up"
        onActivated: root.toggle(false)
    }
    // Off until it is switched on: the cursor goes to corners by accident too.
    ScreenEdgeHandler {
        enabled: root.configuration.Corners === true
        edge: ScreenEdgeHandler.BottomLeftEdge
        onActivated: root.toggle(false)
    }
    ScreenEdgeHandler {
        enabled: root.configuration.Corners === true
        edge: ScreenEdgeHandler.BottomRightEdge
        onActivated: root.toggle(true)
    }
    ShortcutHandler {
        name: "LwkViews App Windows"
        text: "Show the windows of this app"
        sequence: "Ctrl+Down"
        onActivated: root.toggle(true)
    }

    delegate: Rectangle {
        id: page

        readonly property QtObject screen: SceneView.screen
        /// The strip with the desktops.
        readonly property real strip: root.app === "" ? 150 : 0
        property int chosen: -1

        color: "#0b0a09"
        focus: true

        /// Gives every window its place. Nearly square cells in rows.
        function arrange() {
            const cards = [];
            for (let i = 0; i < all.count; i++) {
                const card = all.itemAt(i);
                if (card && card.wanted) {
                    cards.push(card);
                }
            }
            // Those that lie on the left go to the left.
            cards.sort((a, b) => (a.window.x + a.window.width / 2) - (b.window.x + b.window.width / 2));
            const n = cards.length;
            if (n === 0) {
                return;
            }
            const w = width - 80, h = height - strip - 90;
            const columns = Math.max(1, Math.min(n, Math.round(Math.sqrt(n * w / h * 0.8))));
            const rows = Math.ceil(n / columns);
            const cw = w / columns, ch = h / rows;
            cards.forEach((card, i) => {
                const row = Math.floor(i / columns);
                const inRow = row === rows - 1 ? n - row * columns : columns;
                const size = card.window;
                const scale = Math.min(1, (cw - 36) / size.width, (ch - 56) / size.height);
                card.toW = size.width * scale;
                card.toH = size.height * scale;
                card.toX = 40 + (columns - inRow) * cw / 2 + (i % columns) * cw + (cw - card.toW) / 2;
                card.toY = strip + 40 + row * ch + (ch - 24 - card.toH) / 2;
                card.place = i;
            });
        }

        function choose(by) {
            const n = [...Array(all.count).keys()].filter(i => all.itemAt(i)?.wanted).length;
            if (n > 0) {
                chosen = chosen < 0 ? 0 : (chosen + by + n) % n;
            }
        }

        function pick(window) {
            Workspace.activeWindow = window;
            root.finish(false);
        }

        Component.onCompleted: arrange()
        onWidthChanged: arrange()

        Keys.onEscapePressed: root.finish(false)
        Keys.onLeftPressed: choose(-1)
        Keys.onRightPressed: choose(1)
        Keys.onTabPressed: choose(1)
        Keys.onReturnPressed: {
            for (let i = 0; i < all.count; i++) {
                const card = all.itemAt(i);
                if (card && card.wanted && card.place === chosen) {
                    return pick(card.window);
                }
            }
            root.finish(false);
        }

        DesktopBackground {
            anchors.fill: parent
            activity: Workspace.currentActivity
            desktop: Workspace.currentDesktop
            outputName: page.screen.name
        }
        Rectangle {
            anchors.fill: parent
            color: "#0b0a09"
            opacity: 0.6 * root.amount
        }
        TapHandler {
            onTapped: root.finish(false)
        }

        // The dock and the menu bar make room.
        Repeater {
            model: WindowFilterModel {
                desktop: Workspace.currentDesktop
                screenName: page.screen.name
                windowModel: windows
                windowType: WindowFilterModel.Dock
            }
            WindowThumbnail {
                required property QtObject window
                wId: window.internalId
                x: window.x - page.screen.geometry.x
                y: window.y - page.screen.geometry.y
                width: window.width
                height: window.height
                z: 1000
                opacity: 1 - root.amount
                visible: opacity > 0
            }
        }

        Repeater {
            id: all
            onItemAdded: Qt.callLater(page.arrange)
            onItemRemoved: Qt.callLater(page.arrange)

            model: WindowFilterModel {
                activity: Workspace.currentActivity
                desktop: Workspace.currentDesktop
                screenName: page.screen.name
                windowModel: windows
                minimizedWindows: false
                windowType: ~WindowFilterModel.Dock & ~WindowFilterModel.Desktop & ~WindowFilterModel.Notification
                    & ~WindowFilterModel.CriticalNotification
            }

            Item {
                id: card
                required property QtObject window
                readonly property bool wanted: root.app === "" || String(window.resourceClass) === root.app
                property int place: -1
                property real toX: 0
                property real toY: 0
                property real toW: window.width
                property real toH: window.height
                readonly property bool marked: hover.hovered || place === page.chosen

                function between(from, to) {
                    return from + (to - from) * root.amount;
                }

                x: between(window.x - page.screen.geometry.x, toX)
                y: between(window.y - page.screen.geometry.y, toY)
                width: between(window.width, toW)
                height: between(window.height, toH)
                z: hand.active ? 5000 : window.stackingOrder
                opacity: wanted ? 1 : 1 - root.amount
                visible: opacity > 0

                Behavior on toX { NumberAnimation { duration: root.time; easing.type: Easing.OutCubic } }
                Behavior on toY { NumberAnimation { duration: root.time; easing.type: Easing.OutCubic } }

                Item {
                    id: picture
                    width: parent.width
                    height: parent.height
                    scale: hand.active ? 0.5 : 1
                    Behavior on scale { NumberAnimation { duration: 140 } }

                    WindowThumbnail {
                        anchors.fill: parent
                        wId: card.window.internalId
                    }
                    Rectangle {
                        anchors.fill: parent
                        anchors.margins: -5
                        color: "transparent"
                        radius: 12
                        border.width: 2
                        border.color: root.gold
                        opacity: card.marked ? root.amount : 0
                        Behavior on opacity { NumberAnimation { duration: 120 } }
                    }
                    Rectangle {
                        x: -11
                        y: -11
                        width: 24
                        height: 24
                        radius: 12
                        color: shut.hovered ? root.amber : root.gold
                        visible: hover.hovered && !hand.active && root.amount > 0.9
                        Text {
                            anchors.centerIn: parent
                            text: "\u00d7"
                            font.pixelSize: 18
                            color: "#0b0a09"
                        }
                        HoverHandler { id: shut }
                        TapHandler { onTapped: card.window.closeWindow() }
                    }
                }
                Text {
                    anchors.horizontalCenter: parent.horizontalCenter
                    anchors.top: parent.bottom
                    anchors.topMargin: 10
                    width: Math.min(implicitWidth, card.toW + 20)
                    text: card.window.caption
                    elide: Text.ElideRight
                    font.family: "IBM Plex Sans"
                    font.weight: Font.Medium
                    font.pixelSize: 13
                    color: card.marked ? root.amber : root.cream
                    opacity: hand.active ? 0 : root.amount
                }

                HoverHandler { id: hover }
                TapHandler { onTapped: page.pick(card.window) }
                // Onto a desktop in the strip.
                DragHandler {
                    id: hand
                    target: picture
                    onActiveChanged: {
                        if (!active) {
                            const at = page.mapFromItem(null, centroid.scenePosition.x, centroid.scenePosition.y);
                            const over = desktops.childAt(at.x - desktops.x, at.y - desktops.y);
                            if (over && over.desktop) {
                                card.window.desktops = [over.desktop];
                            }
                            picture.x = 0;
                            picture.y = 0;
                        }
                    }
                }
            }
        }

        Rectangle {
            width: parent.width
            height: 142
            y: -height * (1 - root.amount)
            visible: root.app === ""
            color: "#e60b0a09"
            Rectangle {
                width: parent.width
                height: 1
                anchors.bottom: parent.bottom
                color: root.thin(root.amber, 0.34)
            }
        }
        Row {
            id: desktops
            visible: root.app === ""
            anchors.horizontalCenter: parent.horizontalCenter
            y: 14 - 156 * (1 - root.amount)
            spacing: 18
            z: 4000

            Repeater {
                model: VirtualDesktopModel {}
                Item {
                    id: small
                    required property QtObject desktop
                    required property int index
                    readonly property bool here: Workspace.currentDesktop === desktop
                    width: 90 * page.width / page.height
                    height: 116

                    Item {
                        id: view
                        width: parent.width
                        height: 90
                        clip: true
                        DesktopBackground {
                            anchors.fill: parent
                            activity: Workspace.currentActivity
                            desktop: small.desktop
                            outputName: page.screen.name
                        }
                        Repeater {
                            model: WindowFilterModel {
                                desktop: small.desktop
                                screenName: page.screen.name
                                windowModel: windows
                                minimizedWindows: false
                                windowType: ~WindowFilterModel.Dock & ~WindowFilterModel.Desktop & ~WindowFilterModel.Notification
                                    & ~WindowFilterModel.CriticalNotification
                            }
                            WindowThumbnail {
                                required property QtObject window
                                readonly property real part: view.height / page.height
                                wId: window.internalId
                                x: (window.x - page.screen.geometry.x) * part
                                y: (window.y - page.screen.geometry.y) * part
                                width: window.width * part
                                height: window.height * part
                                z: window.stackingOrder
                            }
                        }
                    }
                    Rectangle {
                        anchors.fill: view
                        anchors.margins: -3
                        color: "transparent"
                        radius: 7
                        border.width: 2
                        border.color: small.here ? root.gold : over.hovered ? root.amber : "#2c2720"
                    }
                    Text {
                        anchors.horizontalCenter: parent.horizontalCenter
                        y: 98
                        text: "Desktop " + (small.index + 1)
                        font.family: "IBM Plex Sans"
                        font.weight: Font.Medium
                        font.pixelSize: 12
                        color: small.here ? root.gold : root.cream
                    }
                    Rectangle {
                        x: -9
                        y: -9
                        width: 20
                        height: 20
                        radius: 10
                        color: root.gold
                        visible: over.hovered && Workspace.desktops.length > 1
                        Text {
                            anchors.centerIn: parent
                            text: "\u00d7"
                            font.pixelSize: 15
                            color: "#0b0a09"
                        }
                        TapHandler { onTapped: Workspace.removeDesktop(small.desktop) }
                    }
                    HoverHandler { id: over }
                    TapHandler {
                        onTapped: {
                            if (small.here) {
                                root.finish(false);
                            } else {
                                Workspace.currentDesktop = small.desktop;
                            }
                        }
                    }
                }
            }
            Rectangle {
                width: 46
                height: 90
                radius: 10
                visible: Workspace.desktops.length < 6
                color: more.hovered ? root.thin(root.gold, 0.20) : "#1b1916"
                border.width: 1
                border.color: "#2c2720"
                Text {
                    anchors.centerIn: parent
                    text: "+"
                    font.pixelSize: 24
                    color: root.amber
                }
                HoverHandler { id: more }
                TapHandler { onTapped: Workspace.createDesktop(Workspace.desktops.length, "") }
            }
        }

        WindowModel {
            id: windows
        }
    }
}
