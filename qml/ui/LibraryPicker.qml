import QtQuick
import "../js/Theme.js" as T

// A single-choice menu in the library toolbar. The shell owns which
// menu is open so switching pickers never leaves two lists on screen.
Item {
    id: picker
    property real scale_: 1
    property string title
    property string label
    property url icon: ""
    readonly property bool iconOnly: String(icon) !== ""
    property var options: []
    property var selectedConsole: null
    property string value
    property bool expanded: false
    property bool highlighted: false
    property real menuWidth: 208
    property real maxHeight: 480
    property real rightLimit
    property bool sizing: false
    signal toggle()
    signal picked(string key)
    signal resized(int size)

    component PickerLogo: ConsoleMark {
        required property var platform
        visible: !!platform
        anchors.verticalCenter: parent.verticalCenter
        height: width
        scale_: width / 30
        image: platform ? platform.icon : ""
        abbr: platform ? platform.abbr : ""
        brand: platform ? platform.brand : "other"
    }

    readonly property real logoSpace: selectedConsole ? 26 * scale_ : 0
    width: iconOnly ? height : Math.min(caption.implicitWidth + 48 * scale_ + logoSpace, 188 * scale_)
    height: T.metric.pillH * scale_
    Accessible.role: Accessible.ComboBox
    Accessible.name: iconOnly ? label : title + ": " + label
    Accessible.onPressAction: toggle()

    Rectangle {
        anchors.fill: parent
        radius: height / 2
        color: hit.containsMouse || picker.expanded ? T.color.glassPress : T.color.glassSoft
        border.color: picker.expanded || picker.highlighted ? T.color.accent : T.color.stroke
        Behavior on color { ColorAnimation { duration: T.anim.fast } }
        PickerLogo {
            objectName: "selectedConsoleLogo"
            platform: picker.selectedConsole
            x: 12 * picker.scale_
            width: 20 * picker.scale_
        }
        Image {
            anchors.centerIn: parent
            source: picker.icon
            width: 19 * picker.scale_
            height: width
            sourceSize.width: Math.round(width * 2)
            sourceSize.height: Math.round(height * 2)
        }
        Text {
            id: caption
            visible: !picker.iconOnly
            anchors.verticalCenter: parent.verticalCenter
            x: 14 * picker.scale_ + picker.logoSpace
            width: parent.width - x - 30 * picker.scale_
            text: picker.label
            textFormat: Text.PlainText
            elide: Text.ElideRight
            color: T.color.text
            font.family: T.font.ui
            font.pixelSize: T.size.small * picker.scale_
        }
        Icon {
            visible: !picker.iconOnly
            anchors.verticalCenter: parent.verticalCenter
            anchors.right: parent.right
            anchors.rightMargin: 11 * picker.scale_
            name: "open"
            size: 15 * picker.scale_
            color: picker.highlighted ? T.color.accent : T.color.textMid
            rotation: picker.expanded ? 180 : 0
            Behavior on rotation { NumberAnimation { duration: T.anim.normal; easing.type: Easing.OutCubic } }
        }
        MouseArea {
            id: hit
            anchors.fill: parent
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            onClicked: picker.toggle()
        }
    }

    onExpandedChanged: if (expanded) {
        list.currentIndex = Math.max(0, options.findIndex(o => o.key === value))
        list.positionViewAtIndex(list.currentIndex, ListView.Contain)
        list.forceActiveFocus()
        appear.restart()
    }
    ParallelAnimation {
        id: appear
        NumberAnimation { target: panel; property: "opacity"; from: 0; to: 1; duration: T.anim.fast }
        NumberAnimation { target: panel; property: "scale"; from: 0.96; to: 1; duration: T.anim.normal; easing.type: Easing.OutCubic }
    }

    Rectangle {
        id: panel
        visible: picker.expanded
        x: Math.min(0, picker.rightLimit - width)
        y: picker.height + 8 * picker.scale_
        width: picker.menuWidth * picker.scale_
        readonly property real rowHeight: 35 * picker.scale_
        readonly property int rows: Math.max(1, Math.floor((picker.maxHeight - list.y - inset) / rowHeight))
        height: list.y + Math.min(list.count, rows) * rowHeight + inset
        readonly property real inset: 7 * picker.scale_
        radius: 14 * picker.scale_
        color: T.color.surface
        border.color: T.color.stroke
        transformOrigin: Item.TopRight
        SoftShadow { z: -1; drop: 10 }
        MouseArea { anchors.fill: parent }
        Text {
            x: 18 * picker.scale_
            y: 15 * picker.scale_
            text: picker.title.toUpperCase()
            color: T.color.textMid
            font.family: T.font.ui
            font.pixelSize: T.size.micro * picker.scale_
            font.letterSpacing: picker.scale_
            font.bold: true
        }
        SizeSlider {
            visible: picker.sizing
            x: 12 * picker.scale_
            y: 32 * picker.scale_
            width: panel.width - 2 * x
            scale_: picker.scale_
            value: picker.sizing ? Number(picker.value) : 0
            steps: T.coverRows.length
            onPicked: function(value) {
                list.currentIndex = value
                picker.resized(value)
            }
        }
        ListView {
            id: list
            x: panel.inset
            y: (picker.sizing ? 64 : 37) * picker.scale_
            width: parent.width - 2 * x
            height: parent.height - y - panel.inset
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            Glide { flick: list }
            model: picker.options
            keyNavigationWraps: true
            Keys.onPressed: function(event) {
                if (api.keys.isAccept(event) && currentItem) {
                    event.accepted = true
                    if (!event.isAutoRepeat) picker.picked(currentItem.choice.key)
                }
            }
            delegate: Rectangle {
                readonly property var choice: modelData
                readonly property bool chosen: choice.key === picker.value
                width: list.width
                height: panel.rowHeight
                radius: 8 * picker.scale_
                color: rowHit.containsMouse || ListView.isCurrentItem ? T.color.glassPress
                     : chosen ? T.color.glassSoft : "transparent"
                PickerLogo {
                    platform: choice.platform || null
                    x: 11 * picker.scale_
                    width: 22 * picker.scale_
                }
                CompletionMark {
                    visible: !!choice.status
                    status: choice.status || ""
                    anchors.verticalCenter: parent.verticalCenter
                    x: 11 * picker.scale_
                    width: 13 * picker.scale_
                }
                Text {
                    id: optionLabel
                    anchors.verticalCenter: parent.verticalCenter
                    x: (choice.platform ? 42 : choice.status ? 32 : 11) * picker.scale_
                    width: Math.min(implicitWidth, note.x - x - 6 * picker.scale_
                                    - (gameCount.visible ? gameCount.width + 7 * picker.scale_ : 0))
                    text: choice.label
                    textFormat: Text.PlainText
                    font.family: T.font.ui
                    font.pixelSize: T.size.body * picker.scale_
                    color: chosen ? T.color.accent : T.color.text
                    elide: Text.ElideRight
                }
                Text {
                    id: gameCount
                    visible: choice.count !== undefined
                    anchors.left: optionLabel.right
                    anchors.leftMargin: 7 * picker.scale_
                    anchors.verticalCenter: parent.verticalCenter
                    text: String(choice.count ?? "")
                    font.family: T.font.ui
                    font.pixelSize: T.size.micro * picker.scale_
                    font.features: T.tabular
                    color: T.color.textDim
                }
                Text {
                    id: note
                    anchors.verticalCenter: parent.verticalCenter
                    anchors.right: parent.right
                    anchors.rightMargin: 11 * picker.scale_
                    text: choice.note || ""
                    font.family: T.font.ui
                    font.pixelSize: T.size.small * picker.scale_
                    font.features: T.tabular
                    color: chosen ? T.color.accent : T.color.textDim
                }
                Icon {
                    visible: !!choice.page || (chosen && !choice.note)
                    anchors.verticalCenter: parent.verticalCenter
                    anchors.right: parent.right
                    anchors.rightMargin: 10 * picker.scale_
                    name: choice.page ? "next" : "check"
                    size: 15 * picker.scale_
                    color: choice.page ? T.color.textDim : T.color.accent
                }
                MouseArea {
                    id: rowHit
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: {
                        list.currentIndex = index
                        picker.picked(choice.key)
                    }
                }
            }
        }
        // Show the position in long console lists even without a mouse.
        Rectangle {
            visible: list.contentHeight > list.height
            anchors.right: parent.right
            anchors.rightMargin: 3 * picker.scale_
            y: list.y + list.visibleArea.yPosition * list.height
            width: 3 * picker.scale_
            height: list.visibleArea.heightRatio * list.height
            radius: width / 2
            color: T.color.textDim
        }
    }
}
