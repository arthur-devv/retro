import QtQuick
import "../js/Theme.js" as T

// What the collection is, in four numbers, and how far through it you
// are underneath them.
//
// Beaten and completed are set by hand on the game page, so they count a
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
            anchors.leftMargin: 24 * root.scale_
            anchors.rightMargin: 24 * root.scale_
            spacing: 18 * root.scale_

            // ── the four figures ─────────────────────────────────────
            Row {
                spacing: 0
                width: parent.width

                Repeater {
                    model: [
                        { "label": "TOTAL GAMES", "value": String(root.owned),
                          "note": T.plural(root.consoles, "console", "consoles")
                                + (root.playable < root.owned
                                   ? "  ·  " + (root.owned - root.playable) + " can't launch" : ""),
                          "tint": T.color.text },
                        { "label": "BEATEN", "value": String(root.beaten),
                          "note": "main story finished",
                          "tint": root.beaten > 0 ? T.color.good : T.color.textMid },
                        { "label": "COMPLETED", "value": String(root.completed),
                          "note": "everything finished",
                          "tint": root.completed > 0 ? T.color.purple : T.color.textMid },
                        { "label": "PLAY TIME", "value": T.playTime(root.playTimeTotal) || "—",
                          "note": "tracked by the launcher",
                          "tint": root.playTimeTotal > 0 ? T.color.accent : T.color.textMid }
                    ]

                    delegate: Item {
                        width: content.width / 4
                        height: figure.height

                        Column {
                            id: figure
                            spacing: 2 * root.scale_

                            Text {
                                text: modelData.label
                                font.family: T.font.ui
                                font.pixelSize: T.size.micro * root.scale_
                                font.weight: Font.Bold
                                font.letterSpacing: 1.2 * root.scale_
                                color: T.color.textDim
                            }
                            Text {
                                text: modelData.value
                                font.family: T.font.display
                                font.features: T.tabular
                                font.pixelSize: T.size.hero * root.scale_
                                font.weight: Font.Bold
                                font.letterSpacing: -1 * root.scale_
                                color: modelData.tint
                            }
                            Text {
                                text: modelData.note
                                font.family: T.font.ui
                                font.features: T.tabular
                                font.pixelSize: 10.5 * root.scale_
                                color: T.color.textDim
                                opacity: 0.85
                            }
                        }

                        // Hairline between figures, not after the last.
                        Rectangle {
                            visible: index < 3
                            anchors.right: parent.right
                            anchors.rightMargin: 12 * root.scale_
                            anchors.verticalCenter: parent.verticalCenter
                            width: 1
                            height: 58 * root.scale_
                            color: T.color.strokeSoft
                        }
                    }
                }
            }

            Rectangle {
                width: parent.width
                height: 1
                color: T.color.strokeSoft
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
                        text: "Collection progress"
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
                    height: 7 * root.scale_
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

                Text {
                    width: parent.width
                    text: root.finished === 0
                          ? "Mark a game beaten or completed on its page to start tracking this."
                          : "Finish games to increase your overall percentage."
                    font.family: T.font.ui
                    font.pixelSize: T.size.small * root.scale_
                    color: T.color.textDim
                    opacity: 0.85
                }
            }
        }
    }
}
