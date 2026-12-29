import QtQuick

// Moves a page: the wheel, and anything else that wants to land somewhere.
// Turning the wheel again while it moves adds to where it is going, so a
// quick spin covers ground at once. Place it inside the view it moves.
Item {
    id: root

    property Flickable flick: null
    // One notch of the wheel.
    property real step: flick ? Math.max(72, flick.height * 0.2) : 0

    // Where the page will come to rest.
    readonly property real target: motion.running ? motion.to : flick.contentY
    readonly property real top_: flick.originY - flick.topMargin
    readonly property real bottom_: Math.max(top_, flick.originY + flick.contentHeight
                                                   + flick.bottomMargin - flick.height)

    function to(y) {
        motion.to = Math.max(top_, Math.min(y, bottom_))
        motion.at = flick.contentY
        motion.running = motion.to !== motion.at
    }
    function stop() { motion.stop() }

    FrameAnimation {
        id: motion
        property real to: 0
        property real at: 0
        onTriggered: {
            // A key or a new page has moved it meanwhile, and that wins.
            if (root.flick.contentY !== at) {
                stop()
                return
            }
            // The page can get shorter on the way.
            to = Math.max(root.top_, Math.min(to, root.bottom_))
            const left = to - at
            // Most of the way in a tenth of a second at any refresh rate.
            at = Math.abs(left) < 0.5 ? to
                                      : at + left * (1 - Math.exp(-Math.min(frameTime, 0.05) / 0.04))
            root.flick.contentY = at
            if (at === to)
                stop()
        }
    }

    Connections {
        target: root.flick
        function onMovementStarted() { motion.stop() }
        function onVisibleChanged() { motion.stop() }
    }

    WheelHandler {
        parent: root.flick
        target: null
        enabled: root.flick !== null && root.flick.interactive
        // Qt calls a mouse a touchpad on Wayland, so listen to everything.
        acceptedDevices: PointerDevice.AllDevices
        onWheel: function(event) {
            // A touchpad says how far to go; a wheel only counts notches.
            // Wheels can report pixels too, but never as part of a gesture.
            if (event.pixelDelta.y !== 0 && event.phase !== Qt.NoScrollPhase) {
                motion.stop()
                root.flick.contentY = Math.max(root.top_, Math.min(
                    root.flick.contentY - event.pixelDelta.y, root.bottom_))
            } else {
                root.to(root.target - event.angleDelta.y / 120 * root.step)
            }
        }
    }
}
