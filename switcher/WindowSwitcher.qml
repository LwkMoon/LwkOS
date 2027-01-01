// Command and Tab: the open apps in a row, as tiles like in the dock.
// LwkShell leaves the tiles and the names of the apps as pictures in the
// folder of the session, so both look the same.

import QtQuick
import QtQuick.Window
import QtCore
import org.kde.kwin as KWin

KWin.TabBoxSwitcher {
    id: tabBox

    readonly property string folder: StandardPaths.writableLocation(StandardPaths.RuntimeLocation) + "/lwkos/"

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
    onVisibleChanged: if (visible) dress()

    function windowOf(id) {
        const all = KWin.Workspace.windows;
        for (let i = 0; i < all.length; i++) {
            if (String(all[i].internalId) === String(id)) {
                return all[i];
            }
        }
        return null;
    }

    function keyOf(window) {
        const name = window ? String(window.desktopFileName || window.resourceClass || "") : "";
        return name.replace(/\.desktop$/, "").toLowerCase();
    }

    function step(by) {
        const count = tiles.count;
        if (count > 0) {
            currentIndex = (currentIndex + by + count) % count;
        }
    }

    Window {
        id: panel

        readonly property int count: Math.max(1, tiles.count)
        readonly property int gap: 14
        readonly property int glow: 14
        readonly property real most: tabBox.screenGeometry.width * 0.9 - 2 * glow - 36
        readonly property int side: Math.max(28, Math.min(72, Math.floor(most / count) - gap))
        /// The one that is chosen.
        readonly property Item chosen: tiles.count > 0 ? tiles.itemAt(tabBox.currentIndex) : null

        // Without any window there is nothing to pick.
        visible: tabBox.visible && tiles.count > 0
        flags: Qt.FramelessWindowHint | Qt.BypassWindowManagerHint
        color: "transparent"
        width: Math.round(Math.max(260, count * (side + gap) - gap + 36) + 2 * glow)
        height: side + 96 + 2 * glow
        x: Math.round(tabBox.screenGeometry.x + (tabBox.screenGeometry.width - width) / 2)
        y: Math.round(tabBox.screenGeometry.y + (tabBox.screenGeometry.height - height) / 2)

        // The gold light around it.
        Repeater {
            model: 12
            Rectangle {
                required property int index
                anchors.fill: slab
                anchors.margins: -index - 1
                radius: slab.radius + index + 1
                color: "transparent"
                border.width: 1
                border.color: tabBox.thin(tabBox.gold, 0.2 * Math.exp(-(index + 1) / 5))
            }
        }

        Rectangle {
            id: slab
            anchors.fill: parent
            anchors.margins: panel.glow
            radius: 22
            color: "#fa0f0d0b"
            border.width: 1
            border.color: tabBox.thin(tabBox.amber, 0.70)
        }

        Item {
            id: keys
            anchors.fill: slab
            focus: true

            Keys.onPressed: event => {
                const window = panel.chosen ? tabBox.windowOf(panel.chosen.windowId) : null;
                if (event.key === Qt.Key_Left || event.key === Qt.Key_Up) {
                    tabBox.step(-1);
                } else if (event.key === Qt.Key_Right || event.key === Qt.Key_Down) {
                    tabBox.step(1);
                } else if (event.key === Qt.Key_Q && window) {
                    window.closeWindow();
                } else if (event.key === Qt.Key_H && window) {
                    window.minimized = !window.minimized;
                }
            }

            Row {
                anchors.horizontalCenter: parent.horizontalCenter
                y: 18
                spacing: panel.gap

                Repeater {
                    id: tiles
                    model: tabBox.model

                    delegate: Item {
                        id: tile

                        required property int index
                        required property var windowId
                        required property string caption
                        required property bool minimized

                        readonly property bool on: index === tabBox.currentIndex
                        readonly property string key: tabBox.keyOf(tabBox.windowOf(windowId))

                        width: panel.side
                        height: panel.side

                        Rectangle {
                            anchors.fill: parent
                            anchors.margins: -7
                            radius: width * 0.262
                            visible: tile.on
                            color: tabBox.thin(tabBox.gold, 0.18)
                            border.width: 2
                            border.color: tabBox.gold
                        }
                        Rectangle {
                            anchors.fill: parent
                            radius: width * 0.262
                            visible: picture.status !== Image.Ready
                            color: "#1b1916"
                            border.width: 1
                            border.color: tabBox.thin(tabBox.amber, 0.38)
                            Text {
                                anchors.centerIn: parent
                                text: (tile.key.split(".").pop() || tile.caption).charAt(0).toUpperCase()
                                color: tabBox.amber
                                font.family: "IBM Plex Sans"
                                font.pixelSize: tile.width * 0.5
                            }
                        }
                        Image {
                            id: picture
                            anchors.fill: parent
                            source: tile.key ? tabBox.folder + encodeURIComponent(tile.key) + ".png" : ""
                            cache: false
                            smooth: true
                            mipmap: true
                            opacity: tile.minimized ? 0.55 : 1
                        }
                        MouseArea {
                            anchors.fill: parent
                            anchors.margins: -panel.gap / 2
                            hoverEnabled: true
                            onPositionChanged: tabBox.currentIndex = tile.index
                            onClicked: tabBox.model.activate(tile.index)
                        }
                    }
                }
            }

            Image {
                id: name
                readonly property string key: panel.chosen ? panel.chosen.key : ""
                anchors.horizontalCenter: parent.horizontalCenter
                y: panel.side + 32
                source: key ? tabBox.folder + encodeURIComponent(key) + ".name.png" : ""
                cache: false
                // It is drawn at twice its size.
                width: implicitWidth / 2
                height: implicitHeight / 2
            }
            Text {
                anchors.horizontalCenter: parent.horizontalCenter
                y: panel.side + 32
                visible: name.status !== Image.Ready
                text: name.key.split(".").pop().replace(/^./, c => c.toUpperCase())
                color: tabBox.cream
                font.family: "IBM Plex Sans"
                font.pixelSize: 15
            }
            Text {
                anchors.horizontalCenter: parent.horizontalCenter
                y: panel.side + 56
                width: Math.min(implicitWidth, parent.width - 36)
                elide: Text.ElideRight
                text: panel.chosen ? panel.chosen.caption : ""
                textFormat: Text.PlainText
                color: "#9c9ca3"
                font.family: "IBM Plex Sans"
                font.pixelSize: 12
            }
        }
    }
}
