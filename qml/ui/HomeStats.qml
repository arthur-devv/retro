import QtQuick
import "../js/Theme.js" as T

// What the collection is, in four numbers, and how far through it you
// are underneath them.
//
// Beaten and mastered are set by hand on the game page, so they count a
// deliberate act — not hours, and not a percentage of something nobody
// decided. Play time is the opposite: the launcher times each session
// itself, so it is the one figure here you never have to maintain.
Item {
    id: root

    property real scale_: 1.0
    property int owned: 0
    property int beaten: 0             // the main story, but not everything
    property int completed: 0
    property int consoles: 0
    property int playable: 0
    property real playTimeTotal: 0     // seconds

    readonly property int finished: beaten + completed
    readonly property real fraction: owned > 0 ? finished / owned : 0
    readonly property int percent: Math.round(fraction * 100)

    implicitHeight: panel.height

    Rectangle {
        id: panel
        width: parent.width
        height: content.height + 36 * root.scale_
        radius: T.metric.panelRadius * root.scale_
        color: T.color.surface
        border.width: 1
        border.color: T.color.stroke

        Column {
            id: content
            anchors.verticalCenter: parent.verticalCenter
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.leftMargin: 18 * root.scale_
            anchors.rightMargin: 18 * root.scale_
            spacing: 18 * root.scale_

            // ── the four figures ─────────────────────────────────────
            Grid {
                id: figures
                columns: width < 720 * root.scale_ ? 2 : 4
                rowSpacing: 16 * root.scale_
                width: parent.width

                Repeater {
                    model: [
                        { "label": "Games", "value": String(root.owned), "icon": "games",
                          "note": T.plural(root.consoles, "console", "consoles")
                                + (root.playable < root.owned
                                   ? "  ·  " + (root.owned - root.playable) + " can't launch" : ""),
                          "tint": T.color.accent },
                        { "label": "Play time", "value": T.playTime(root.playTimeTotal) || "—", "icon": "clock",
                          "tint": T.color.gold },
                        { "label": "Beaten", "value": String(root.beaten), "icon": "flag",
                          "tint": T.color.good },
                        { "label": "Mastered", "value": String(root.completed), "icon": "trophy",
                          "tint": T.color.purple }
                    ]

                    delegate: Item {
                        width: figures.width / figures.columns
                        height: Math.max(chip.height, figure.height)

                        Rectangle {
                            id: chip
                            width: 38 * root.scale_
                            height: width
                            radius: 11 * root.scale_
                            anchors.verticalCenter: parent.verticalCenter
                            color: Qt.alpha(modelData.tint, 0.14)
                            Icon {
                                anchors.centerIn: parent
                                name: modelData.icon
                                size: 20 * root.scale_
                                color: modelData.tint
                            }
                        }
                        Column {
                            id: figure
                            anchors.left: chip.right
                            anchors.leftMargin: 11 * root.scale_
                            anchors.right: parent.right
                                                        anchors.verticalCenter: parent.verticalCenter

                            Text {
                                width: parent.width
                                elide: Text.ElideRight
                                text: modelData.value
                                font.family: T.font.display
                                font.features: T.tabular
                                font.pixelSize: 21 * root.scale_
                                font.weight: Font.Bold
                                font.letterSpacing: -0.3 * root.scale_
                                color: T.color.text
                            }
                            Text {
                                width: parent.width
                                elide: Text.ElideRight
                                text: modelData.label + (modelData.note ? " · " + modelData.note : "")
                                font.family: T.font.ui
                                font.features: T.tabular
                                font.pixelSize: T.size.micro * root.scale_
                                color: T.color.textDim
                            }
                        }
                    }
                }
            }

            // ── the bar ──────────────────────────────────────────────
            Column {
                width: parent.width
                spacing: 8 * root.scale_

                Item {
                    width: parent.width
                    height: progressLabel.height

                    Text {
                        id: progressLabel
                        anchors.left: parent.left
                        text: "Progress"
                        font.family: T.font.ui
                        font.pixelSize: T.size.body * root.scale_
                        font.weight: Font.DemiBold
                        color: T.color.text
                    }
                    Text {
                        anchors.right: parent.right
                        anchors.baseline: progressLabel.baseline
                        text: root.finished + " / " + root.owned + " finished  ·  " + root.percent + "%"
                        font.family: T.font.ui
                        font.features: T.tabular
                        font.pixelSize: T.size.small * root.scale_
                        color: T.color.textMid
                    }
                }

                Rectangle {
                    width: parent.width
                    height: 6 * root.scale_
                    radius: height / 2
                    color: T.color.glassLift

                    // Completed first, then beaten showing past its end.
                    Rectangle {
                        // A single finished game out of a hundred is
                        // still worth seeing, so the bar never renders
                        // thinner than its own cap.
                        width: root.finished === 0 ? 0
                             : Math.max(height, parent.width * root.fraction)
                        height: parent.height
                        radius: height / 2
                        color: T.color.good
                        Behavior on width {
                            NumberAnimation { duration: T.anim.slow
                                              easing.type: Easing.OutCubic }
                        }
                    }
                    Rectangle {
                        width: root.completed === 0 ? 0
                             : Math.max(height, parent.width * root.completed / root.owned)
                        height: parent.height
                        radius: height / 2
                        color: T.color.purple
                        Behavior on width {
                            NumberAnimation { duration: T.anim.slow
                                              easing.type: Easing.OutCubic }
                        }
                    }
                }
            }
        }
    }
}
