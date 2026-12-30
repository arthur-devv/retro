import QtQuick
import Qt.labs.folderlistmodel
import "../js/Theme.js" as T

// Choose one file or folder from this computer, with a keyboard, a
// controller or a pointer.
FocusScope {
    id: root

    property real scale_: 1.0
    property string title: ""
    property string help: ""
    property string folder: ""
    // Choose the folder that is shown instead of a file in it.
    property bool folders: false

    signal picked(string fileUrl)
    signal cancelled()

    function open() {
        if (folder === "")
            folder = api.home
        visible = true
        list.forceActiveFocus()
    }
    function goTo(path) {
        folder = path
        list.currentIndex = 0
    }
    function goUp() {
        const cut = folder.replace(/\/+$/, "").lastIndexOf("/")
        goTo(cut > 0 ? folder.substring(0, cut) : "/")
    }
    function pickFolder() {
        picked(String(files.folder))
    }
    function activate(index) {
        if (index < 0 || index >= files.count)
            return
        if (files.get(index, "fileIsDir"))
            goTo(String(files.get(index, "filePath")))
        else
            picked(String(files.get(index, "fileUrl")))
    }

    FolderListModel {
        id: files
        folder: root.folder ? "file://" + root.folder.split("/").map(encodeURIComponent).join("/") : ""
        showDirsFirst: true
        showFiles: !root.folders
        showDotAndDotDot: false
        caseSensitive: false
    }

    Rectangle {
        anchors.fill: parent
        color: "#E60B0D11"
        MouseArea { anchors.fill: parent; hoverEnabled: true; onClicked: root.cancelled() }
    }

    Rectangle {
        anchors.centerIn: parent
        width: Math.min(parent.width - 60 * root.scale_, 700 * root.scale_)
        height: Math.min(parent.height - 60 * root.scale_, 620 * root.scale_)
        radius: T.metric.panelRadius * root.scale_
        color: T.color.surface
        border.width: 1
        border.color: T.color.stroke

        MouseArea { anchors.fill: parent }

        Column {
            id: head
            anchors.top: parent.top
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.margins: 22 * root.scale_
            spacing: 6 * root.scale_
            Text {
                width: parent.width
                textFormat: Text.PlainText
                text: root.title
                font.family: T.font.display
                font.pixelSize: T.size.large * root.scale_
                font.weight: Font.Bold
                color: T.color.text
                elide: Text.ElideRight
            }
            Text {
                width: parent.width
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                text: root.help
                font.family: T.font.ui
                font.pixelSize: T.size.small * root.scale_
                color: T.color.textMid
            }
            Text {
                width: parent.width
                textFormat: Text.PlainText
                text: root.folder
                font.family: T.font.mono
                font.pixelSize: T.size.micro * root.scale_
                color: T.color.textDim
                elide: Text.ElideLeft
            }
        }

        ListView {
            id: list
            anchors.top: head.bottom
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.bottom: foot.top
            anchors.margins: 12 * root.scale_
            clip: true
            focus: true
            boundsBehavior: Flickable.StopAtBounds
            Glide { flick: list }
            model: files

            delegate: Rectangle {
                width: list.width
                height: 34 * root.scale_
                radius: 8 * root.scale_
                color: ListView.isCurrentItem || rowMouse.containsMouse ? T.color.surfaceUp : "transparent"
                Text {
                    anchors.fill: parent
                    anchors.leftMargin: 12 * root.scale_
                    anchors.rightMargin: 12 * root.scale_
                    verticalAlignment: Text.AlignVCenter
                    textFormat: Text.PlainText
                    text: fileName + (fileIsDir ? "/" : "")
                    font.family: T.font.ui
                    font.pixelSize: T.size.body * root.scale_
                    color: fileIsDir ? T.color.textMid : T.color.text
                    elide: Text.ElideMiddle
                }
                MouseArea {
                    id: rowMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: root.activate(index)
                }
            }

            Keys.onPressed: function(event) {
                if (api.keys.isAccept(event) && !event.isAutoRepeat)
                    root.activate(list.currentIndex)
                else if (event.key === Qt.Key_Left || event.key === Qt.Key_Backspace)
                    root.goUp()
                else if (event.key === Qt.Key_Right && root.folders)
                    root.pickFolder()
                else if (api.keys.isCancel(event) && !event.isAutoRepeat)
                    root.cancelled()
                else
                    return
                event.accepted = true
            }
        }
        ScrollHint { flick: list; scale_: root.scale_ }

        Row {
            id: foot
            anchors.left: parent.left
            anchors.bottom: parent.bottom
            anchors.margins: 18 * root.scale_
            spacing: 9 * root.scale_
            PillButton {
                scale_: root.scale_
                visible: root.folders
                primary: true
                text: "Use this folder  →"
                onActivated: root.pickFolder()
            }
            PillButton { scale_: root.scale_; text: "Up one folder"; onActivated: root.goUp() }
            PillButton { scale_: root.scale_; text: "Cancel"; onActivated: root.cancelled() }
        }
    }
}
