// What is on the screen while it is locked. The locking itself, and checking
// the password, is KWin's part. This only draws it, with nothing but plain
// QtQuick, so there is little that could be missing.
import QtQuick

Item {
    id: root

    // KWin fills these in.
    property bool locked: false
    property bool viewVisible: false
    property bool suspendToRamSupported: false
    signal suspendToRam()

    readonly property color gold: setting("gold", "#E9A23D")
    readonly property color amber: setting("amber", "#F4C877")
    readonly property color cream: setting("cream", "#FFE3B0")
    readonly property color deep: setting("deep", "#D68E30")
    readonly property color dim: "#9C9CA3"
    readonly property string face: "IBM Plex Sans"
    readonly property real unit: Math.max(0.7, Math.min(width / 1920, height / 1080))

    property date now: new Date()
    // Another screen has a lock of its own. Only the one with the password answers.
    property bool asked: false
    property string say: ""
    property bool caps: false

    function setting(name, otherwise) {
        return typeof config !== "undefined" && config && config[name] ? config[name] : otherwise;
    }
    function open() {
        if (authenticator.busy || secret.text === "")
            return;
        say = "";
        asked = true;
        authenticator.startAuthenticating();
    }

    Timer { interval: 1000; running: true; repeat: true; triggeredOnStart: true; onTriggered: root.now = new Date() }

    Rectangle { anchors.fill: parent; color: "#0B0A09" }
    Image {
        id: picture
        anchors.fill: parent
        source: "file://" + root.setting("wallpaper", "/usr/share/backgrounds/lwkos/lwkmoon.jpg").split("/").map(encodeURIComponent).join("/")
        fillMode: Image.PreserveAspectCrop
        sourceSize: Qt.size(root.width, root.height)
        opacity: root.viewVisible && status === Image.Ready ? 1 : 0
        Behavior on opacity { NumberAnimation { duration: 400; easing.type: Easing.OutCubic } }
    }
    // The words have to be readable on every picture.
    Rectangle {
        anchors.fill: parent
        gradient: Gradient {
            GradientStop { position: 0.0; color: "#B00B0A09" }
            GradientStop { position: 0.45; color: "#660B0A09" }
            GradientStop { position: 1.0; color: "#D90B0A09" }
        }
    }

    MouseArea { anchors.fill: parent; onClicked: secret.forceActiveFocus() }

    Column {
        anchors.horizontalCenter: parent.horizontalCenter
        y: root.height * 0.14
        spacing: 2 * root.unit
        Text {
            anchors.horizontalCenter: parent.horizontalCenter
            text: Qt.formatDate(root.now, "dddd, d MMMM")
            color: root.amber
            font { family: root.face; pixelSize: 26 * root.unit; weight: Font.Medium }
        }
        Text {
            anchors.horizontalCenter: parent.horizontalCenter
            text: Qt.formatTime(root.now, root.setting("clock", "HH:mm"))
            color: root.cream
            font { family: root.face; pixelSize: 148 * root.unit; weight: Font.DemiBold; features: { "tnum": 1 } }
        }
    }

    Column {
        id: person
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.bottom: parent.bottom
        anchors.bottomMargin: root.height * 0.13
        spacing: 16 * root.unit

        // The moon, or their picture when there is one.
        Item {
            anchors.horizontalCenter: parent.horizontalCenter
            width: 92 * root.unit
            height: width
            Rectangle { anchors.fill: parent; radius: width / 2; color: "#1B1916"; border { color: root.gold; width: 2 } }
            Canvas {
                anchors.fill: parent
                onPaint: {
                    // The same sign as in shell/src/mark.rs, for a moon with a radius of 1. From the front to the back.
                    const c = getContext("2d"), r = width * 0.26;
                    const disc = (x, y, r, how, color) => {
                        c.globalCompositeOperation = how;
                        c.fillStyle = color;
                        c.beginPath();
                        c.arc(x, y, r, 0, Math.PI * 2);
                        c.fill();
                    };
                    const only = (x, y, r) => {
                        c.globalCompositeOperation = "destination-out";
                        c.fillRule = Qt.OddEvenFill;
                        c.beginPath();
                        c.rect(-3, -3, 6, 6);
                        c.moveTo(x + r, y);
                        c.arc(x, y, r, 0, Math.PI * 2);
                        c.fill();
                        c.fillRule = Qt.WindingFill;
                    };
                    c.reset();
                    c.translate(width / 2, height / 2);
                    c.scale(r, r);
                    disc(0.36, -0.2, 0.93, "source-over", root.gold);
                    only(0.261, -0.978, 1.348);
                    disc(0.36, -0.2, 0.93, "destination-over", root.deep);
                    disc(0.261, -0.978, 1.348, "destination-over", root.cream);
                    disc(0, 0, 1, "destination-over", root.amber);
                    only(0, 0, 1);
                    disc(0.46, -0.3, 0.86, "destination-out", "black");
                    c.globalCompositeOperation = "source-over";
                    c.fillStyle = root.gold;
                    c.beginPath();
                    c.moveTo(0.538, -0.697);
                    c.quadraticCurveTo(0.555, -0.398, 0.754, -0.252);
                    c.quadraticCurveTo(0.508, -0.177, 0.358, 0.153);
                    c.quadraticCurveTo(0.354, -0.210, 0.160, -0.378);
                    c.quadraticCurveTo(0.401, -0.431, 0.538, -0.697);
                    c.fill();
                    disc(0.337, -0.435, 0.272, "source-atop", root.cream);
                }
            }
        }
        Text {
            anchors.horizontalCenter: parent.horizontalCenter
            text: typeof kscreenlocker_userName !== "undefined" ? kscreenlocker_userName : ""
            color: root.cream
            font { family: root.face; pixelSize: 24 * root.unit; weight: Font.Medium }
        }

        Rectangle {
            id: pill
            property real push: 0
            anchors.horizontalCenter: parent.horizontalCenter
            anchors.horizontalCenterOffset: push
            width: 320 * root.unit
            height: 48 * root.unit
            radius: height / 2
            color: "#E61B1916"
            border { color: secret.activeFocus ? root.gold : "#2C2720"; width: secret.activeFocus ? 2 : 1 }

            TextInput {
                id: secret
                anchors { fill: parent; leftMargin: 22 * root.unit; rightMargin: 54 * root.unit }
                verticalAlignment: TextInput.AlignVCenter
                echoMode: TextInput.Password
                passwordCharacter: "\u25CF"
                focus: true
                clip: true
                readOnly: authenticator.busy
                color: root.cream
                selectionColor: root.gold
                font { family: root.face; pixelSize: 17 * root.unit; letterSpacing: 2 }
                cursorDelegate: Rectangle { width: 2; color: root.gold; visible: secret.activeFocus && secret.text !== "" }
                Keys.onPressed: event => {
                    if (event.key === Qt.Key_Escape) {
                        secret.text = "";
                        event.accepted = true;
                    } else if (/^[a-zA-Z]$/.test(event.text)) {
                        const big = event.text === event.text.toUpperCase();
                        root.caps = big !== Boolean(event.modifiers & Qt.ShiftModifier);
                    }
                }
                onAccepted: root.open()
                onTextEdited: root.say = ""
            }
            Text {
                anchors { left: secret.left; verticalCenter: parent.verticalCenter }
                visible: secret.text === ""
                text: "Password"
                color: root.dim
                font { family: root.face; pixelSize: 16 * root.unit }
            }
            Rectangle {
                anchors { right: parent.right; rightMargin: 6 * root.unit; verticalCenter: parent.verticalCenter }
                width: 36 * root.unit
                height: width
                radius: width / 2
                color: go.containsMouse ? root.amber : root.gold
                opacity: secret.text === "" ? 0.35 : 1
                Text {
                    id: arrow
                    anchors.centerIn: parent
                    text: "\u2192"
                    color: "#0B0A09"
                    font { family: root.face; pixelSize: 19 * root.unit; weight: Font.DemiBold }
                }
                SequentialAnimation {
                    running: authenticator.busy
                    loops: Animation.Infinite
                    alwaysRunToEnd: true
                    NumberAnimation { target: arrow; property: "opacity"; to: 0.25; duration: 260 }
                    NumberAnimation { target: arrow; property: "opacity"; to: 1; duration: 260 }
                }
                MouseArea { id: go; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: root.open() }
            }
            SequentialAnimation {
                id: shake
                NumberAnimation { target: pill; property: "push"; to: -12; duration: 50 }
                NumberAnimation { target: pill; property: "push"; to: 12; duration: 80 }
                NumberAnimation { target: pill; property: "push"; to: -7; duration: 80 }
                NumberAnimation { target: pill; property: "push"; to: 0; duration: 70 }
            }
        }
        Text {
            anchors.horizontalCenter: parent.horizontalCenter
            height: 22 * root.unit
            text: root.say !== "" ? root.say : root.caps ? "Caps Lock is on" : root.setting("hint", "")
            color: root.say !== "" ? "#FF8A7A" : root.dim
            font { family: root.face; pixelSize: 15 * root.unit }
        }
    }

    Text {
        anchors { horizontalCenter: parent.horizontalCenter; bottom: parent.bottom; bottomMargin: 34 * root.unit }
        visible: root.suspendToRamSupported
        text: "Sleep"
        color: rest.containsMouse ? root.cream : root.dim
        font { family: root.face; pixelSize: 15 * root.unit; weight: Font.Medium }
        MouseArea { id: rest; anchors { fill: parent; margins: -12 } hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: root.suspendToRam() }
    }

    Connections {
        target: authenticator
        function onPromptForSecretChanged() {
            if (!root.asked)
                return;
            root.asked = false;
            authenticator.respond(secret.text);
        }
        function onFailed(kind) {
            // Zero is the password. Others are a finger or a card.
            if (kind !== undefined && Number(kind) !== 0)
                return;
            root.asked = false;
            if (secret.text !== "") {
                root.say = "That is not it. Try again.";
                shake.restart();
            }
            secret.text = "";
            secret.forceActiveFocus();
        }
        function onSucceeded() { Qt.quit(); }
    }

    Component.onCompleted: secret.forceActiveFocus()
}
