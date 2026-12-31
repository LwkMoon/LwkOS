// Shows where a window will land when it is dragged to an edge.
import QtQuick
import QtQuick.Window

Window {
    id: window

    // KWin gives the place as `outline`.
    readonly property rect all: outline.unifiedGeometry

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
            color: "#33e9a23d"
            border.color: "#e9a23d"
            border.width: 2
        }
    }
}
