import NiblaCore
import UIKit

/// Follows the pen and turns what it does into strokes. A finger draws too, so it can be
/// tried without a pencil.
class PenInput: UIView {
    private let page: any InkTarget
    private let tools: any Tools
    private var recorder: StrokeRecorder?
    private var pen: UITouch?
    private var timer: Timer?

    /// The stroke under the pen.
    var liveStroke: Stroke? { recorder?.stroke }

    /// Screen points for each point of the page.
    var scale: CGFloat { bounds.width / page.size.width }

    init(page: any InkTarget, tools: any Tools) {
        self.page = page
        self.tools = tools
        super.init(frame: .zero)
        isMultipleTouchEnabled = true  // Or a resting palm would keep the pencil from drawing.
    }

    required init?(coder: NSCoder) { fatalError("not used") }

    /// Called when the stroke under the pen changes, so that it can be drawn.
    func liveInkChanged() {}

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard page.canEdit else { return }
        guard let touch = touches.first(where: { $0.type == .pencil }) ?? touches.first else { return }
        if let pen {
            // A pencil takes over from a palm or finger that landed first.
            guard touch.type == .pencil, pen.type != .pencil else { return }
            takeBack()
        }
        pen = touch
        let sinceTouch = ProcessInfo.processInfo.systemUptime - touch.timestamp
        let style = tools.pen
        recorder = StrokeRecorder(sample(touch), start: Date.now - sinceTouch, color: style.color, width: style.width)
        timer = .scheduledTimer(withTimeInterval: 0.5, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated { _ = self?.send() }
        }
        liveInkChanged()
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard let pen, touches.contains(pen) else { return }
        record(pen, event)
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard let pen, touches.contains(pen) else { return }
        record(pen, event)
        finish()
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard let pen, touches.contains(pen) else { return }
        // iPadOS cancels a touch when a call or a system gesture interrupts it. What the
        // pencil wrote until then was meant, so keep it. A finger may have been a palm.
        if pen.type == .pencil {
            finish()
        } else {
            takeBack()
        }
    }

    private func record(_ pen: UITouch, _ event: UIEvent?) {
        // The screen refreshes less often than the pen reports, so one event can hold several samples.
        for touch in event?.coalescedTouches(for: pen) ?? [pen] {
            recorder?.add(sample(touch))
        }
        liveInkChanged()
    }

    /// Sends what the core doesn't have yet.
    private func send() {
        do {
            page.send(try recorder?.unsent())
        } catch {
            page.refused(error)
        }
    }

    private func finish() {
        send()
        // Shown even if the core refused it, so that the ink doesn't vanish.
        if let stroke = recorder?.stroke {
            page.finish(stroke)
        }
        stop()
    }

    private func takeBack() {
        page.send(recorder?.cancelled())
        stop()
    }

    private func stop() {
        timer?.invalidate()
        timer = nil
        recorder = nil
        pen = nil
        liveInkChanged()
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
