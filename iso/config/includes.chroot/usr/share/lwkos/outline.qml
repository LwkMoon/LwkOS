// Shows where a window will land when it is dragged to an edge.
import QtQuick
import QtQuick.Window
import QtCore

Window {
    id: window

    // KWin gives the place as `outline`.
    readonly property rect all: outline.unifiedGeometry

    // The colors that were picked. LwkShell leaves them in the folder of the session.
    property color gold: "#e9a23d"
    property color amber: "#f4c877"
    property color cream: "#ffe3b0"
    Settings {
        id: look
        location: StandardPaths.writableLocation(StandardPaths.RuntimeLocation) + "/lwkos/look.ini"
    }
    function dress() {
        look.sync();
        gold = "#" + look.value("gold", "e9a23d");
        amber = "#" + look.value("amber", "f4c877");
        cream = "#" + look.value("cream", "ffe3b0");
    }
    function thin(ink, much) {
        return Qt.rgba(ink.r, ink.g, ink.b, much);
    }
    Component.onCompleted: dress()

    function place(at, moves) {
        slab.moves = moves;
        slab.x = at.x - all.x;
        slab.y = at.y - all.y;
        slab.width = at.width;
        slab.height = at.height;
    }

    flags: Qt.BypassWindowManagerHint | Qt.FramelessWindowHint
    color: "transparent"
    x: all.x
    y: all.y
    width: all.width
    height: all.height
    visible: outline.active

    onVisibleChanged: {
        if (!visible)
            return;
        dress();
        // It grows out of the window that is held.
        if (outline.visualParentGeometry.width > 0)
            place(outline.visualParentGeometry, false);
        place(outline.geometry, outline.visualParentGeometry.width > 0);
    }

    Connections {
        target: outline
        function onUnifiedGeometryChanged() {
            if (window.visible)
                window.place(outline.geometry, false);
        }
    }

    Item {
        id: slab

        property bool moves: false

        Behavior on x { enabled: slab.moves; NumberAnimation { duration: 220; easing.type: Easing.OutCubic } }
        Behavior on y { enabled: slab.moves; NumberAnimation { duration: 220; easing.type: Easing.OutCubic } }
        Behavior on width { enabled: slab.moves; NumberAnimation { duration: 220; easing.type: Easing.OutCubic } }
        Behavior on height { enabled: slab.moves; NumberAnimation { duration: 220; easing.type: Easing.OutCubic } }

        Rectangle {
            anchors.fill: parent
            anchors.margins: 8
            radius: 16
            color: window.thin(window.gold, 0.20)
            border.color: window.gold
            border.width: 2
        }
    }
}
