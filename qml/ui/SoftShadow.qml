import QtQuick

// A soft shadow around whatever it fills. One stretched picture, so that a
// page full of covers still draws in one go.
BorderImage {
    property real drop: 6

    anchors.fill: parent
    anchors.margins: -24
    anchors.topMargin: -24 + drop
    anchors.bottomMargin: -24 - drop
    source: Qt.resolvedUrl("icons/shadow.png")
    border { left: 36; right: 36; top: 36; bottom: 36 }
}
