// What you see while LwkOS is copied.
import QtQuick 2.15

Rectangle {
    id: show
    color: "#0B0A09"

    property int at: 0
    property var lines: [
        ["It is being copied", "This takes a few minutes. Leave the lid open and the charger in."],
        ["The Windows key is Command", "Copy, paste, undo, save, find: all of it with the Windows key, like on a Mac."],
        ["The notch has more in it", "Music, a timer, what you copied, a shelf for files. Move the cursor to it."],
        ["Lwk lives here too", "He shows you around after the first start. Control, Windows and B call him."],
        ["Everything has a switch", "What you do not like can be turned off in LwkSettings."],
        ["Nothing is sent home", "No account, no ads, nobody counting. What goes to the internet is listed in the settings."]
    ]

    function onActivate() { at = 0; next.running = true; }
    function onLeave() { next.running = false; }

    Timer { id: next; interval: 9000; repeat: true; running: true; onTriggered: change.restart() }

    SequentialAnimation {
        id: change
        NumberAnimation { target: words; property: "opacity"; to: 0; duration: 350 }
        ScriptAction { script: show.at = (show.at + 1) % show.lines.length }
        NumberAnimation { target: words; property: "opacity"; to: 1; duration: 350 }
    }

    Image {
        id: moon
        source: "moon.png"
        width: 120; height: 120; smooth: true; mipmap: true
        anchors.horizontalCenter: parent.horizontalCenter
        y: parent.height * 0.24
    }
    Column {
        id: words
        width: parent.width * 0.8
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.top: moon.bottom
        anchors.topMargin: 34
        spacing: 12
        Text {
            width: parent.width; horizontalAlignment: Text.AlignHCenter; wrapMode: Text.WordWrap
            text: show.lines[show.at][0]; color: "#FFE3B0"; font.pixelSize: 25; font.family: "IBM Plex Sans"; font.weight: Font.DemiBold
        }
        Text {
            width: parent.width; horizontalAlignment: Text.AlignHCenter; wrapMode: Text.WordWrap
            text: show.lines[show.at][1]; color: "#9C9CA3"; font.pixelSize: 15; font.family: "IBM Plex Sans"
        }
    }
}
