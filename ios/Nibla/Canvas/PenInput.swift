import NiblaCore
import UIKit

/// Passes touches on to `PenTouches`, which decides what is writing and what is a palm, and
/// its answers to `InkSender`, which saves them. Those two are in NiblaCore, where tests can
/// replay touches without an iPad. This only translates between them and UIKit.
class PenInput: UIView {
    /// Fingers stop drawing in every window once a pencil has written, so that a palm can't
    /// leave marks. Opening the app again lets them draw, in case the pencil is gone or flat,
    /// unless the iPad's own setting says that only the pencil draws.
    private static var pencilHasWritten = false

    private let page: any InkTarget
    private let tools: any Tools
    private let sender: InkSender
    private var touches = PenTouches()
    private var timer: Timer?

    /// The ink that isn't on the page yet, back to front.
    var liveInk: [LiveInk] { sender.unfinished + touches.liveInk }

    /// Screen points for each point of the page.
    var scale: CGFloat { bounds.width / page.size.width }

    init(page: any InkTarget, tools: any Tools) {
        self.page = page
        self.tools = tools
        sender = InkSender(page: page)
        super.init(frame: .zero)
        isMultipleTouchEnabled = true  // Or a resting palm would keep the pencil from drawing.
        sender.onProgress = { [weak self] in self?.liveInkChanged() }
        // One comes before the app saves on its way out. The other catches a stroke that
        // iPadOS ended in between.
        for name in [UIScene.willDeactivateNotification, UIScene.didEnterBackgroundNotification] {
            NotificationCenter.default.addObserver(self, selector: #selector(pause), name: name, object: nil)
        }
    }

    required init?(coder: NSCoder) { fatalError("not used") }

    /// Called when the ink that isn't on the page yet changes, so that it can be drawn.
    func liveInkChanged() {}

    // MARK: Touches

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard page.canEdit else { return }
        if Self.pencilHasWritten || UIPencilInteraction.prefersPencilOnlyDrawing {
            self.touches.fingersDraw = false
        }
        self.touches.scale = scale
        for touch in touches {
            let isPencil = touch.type == .pencil
            if isPencil {
                Self.pencilHasWritten = true
            }
            let landing = readings(of: touch, event)
            let sinceTouch = ProcessInfo.processInfo.systemUptime - (landing.first?.sample.time ?? touch.timestamp)
            perform(
                self.touches.began(
                    id(of: touch), isPencil: isPencil, readings: landing, start: Date.now - sinceTouch, style: tools.pen))
        }
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
        record(touches, event)
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
        record(touches, event)
        for touch in touches {
            perform(self.touches.ended(id(of: touch)))
        }
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) {
        for touch in touches {
            perform(self.touches.cancelled(id(of: touch)))
        }
    }

    /// Apple first guesses some values, such as the force, and sends the real ones here.
    override func touchesEstimatedPropertiesUpdated(_ touches: Set<UITouch>) {
        for touch in touches {
            if let estimate = touch.estimationUpdateIndex?.intValue {
                let isFinal = touch.estimatedPropertiesExpectingUpdates.isEmpty
                perform(self.touches.corrected(estimate, with: sample(touch), isFinal: isFinal))
            }
        }
    }

    private func record(_ touches: Set<UITouch>, _ event: UIEvent?) {
        // The page may have changed size since the touch landed.
        self.touches.scale = scale
        var moves: [TouchMove] = []
        for touch in touches {
            var predicted: [PenSample] = []
            for guess in event?.predictedTouches(for: touch) ?? [] {
                predicted.append(sample(guess))
            }
            moves.append(TouchMove(id: id(of: touch), readings: readings(of: touch, event), predicted: predicted))
        }
        perform(self.touches.moved(moves))
    }

    // MARK: Saving

    private func perform(_ steps: [InkStep]) {
        sender.perform(steps)
        keepTime()
        liveInkChanged()
    }

    /// Runs a timer while there is something to save or wait for.
    private func keepTime() {
        if touches.isIdle {
            timer?.invalidate()
            timer = nil
        } else if timer == nil {
            let timer = Timer(timeInterval: 0.5, repeats: true) { [weak self] _ in
                MainActor.assumeIsolated { self?.tick() }
            }
            // The usual mode stops while something scrolls.
            RunLoop.main.add(timer, forMode: .common)
            self.timer = timer
        }
    }

    private func tick() {
        var steps = touches.tick(at: ProcessInfo.processInfo.systemUptime)
        // A slow iPad may still be preparing a long stroke. Then the next tick sends the rest.
        if sender.isIdle {
            steps += touches.unsent()
        }
        perform(steps)
    }

    /// The app may be paused soon, so everything must be with the core before this returns.
    @objc private func pause() {
        perform(touches.pause())
        sender.sendNow()
    }

    override func willMove(toWindow window: UIWindow?) {
        super.willMove(toWindow: window)
        // The page goes away, and a touch that is still down may never say that it ended.
        if window == nil {
            perform(touches.stop())
            sender.sendNow()
        }
    }

    // MARK: Translating

    /// UIKit keeps one object for a touch, from landing to lifting.
    private func id(of touch: UITouch) -> Int {
        Int(bitPattern: ObjectIdentifier(touch))
    }

    /// The screen refreshes less often than the pen reports, so one event can hold several.
    private func readings(of touch: UITouch, _ event: UIEvent?) -> [TouchReading] {
        var all = event?.coalescedTouches(for: touch) ?? []
        if all.isEmpty {
            all = [touch]
        }
        var readings: [TouchReading] = []
        for one in all {
            var estimate: Int?
            if !one.estimatedPropertiesExpectingUpdates.isEmpty {
                estimate = one.estimationUpdateIndex?.intValue
            }
            readings.append(TouchReading(sample(one), radius: one.majorRadius, estimate: estimate))
        }
        return readings
    }

    private func sample(_ touch: UITouch) -> PenSample {
        let place = touch.preciseLocation(in: self)
        var pencil: PenSample.Pencil?
        if touch.type == .pencil {
            var force: Double?
            if touch.maximumPossibleForce > 0 {
                force = touch.force / touch.maximumPossibleForce
            }
            pencil = .init(
                force: force, altitude: touch.altitudeAngle, azimuth: touch.azimuthAngle(in: self), roll: touch.rollAngle)
        }
        return PenSample(x: place.x / scale, y: place.y / scale, time: touch.timestamp, pencil: pencil)
    }
}
