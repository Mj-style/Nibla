import NiblaCore
import SwiftUI

/// Draws the trial page and records new strokes. Plain on purpose: one width, one
/// color, no eraser. A finger draws too, so it can be tried without a pencil.
struct TrialCanvas: UIViewRepresentable {
    let page: TrialPage

    func makeUIView(context: Context) -> CanvasView { CanvasView(page: page) }

    func updateUIView(_ view: CanvasView, context: Context) {
        view.saved = page.strokes
    }
}

final class CanvasView: UIView {
    var saved: [Stroke] = [] {
        didSet { setNeedsDisplay() }
    }
    private let page: TrialPage
    private var recorder: StrokeRecorder?
    private var pen: UITouch?
    private var timer: Timer?

    init(page: TrialPage) {
        self.page = page
        super.init(frame: .zero)
        backgroundColor = .white
        contentMode = .redraw
        isAccessibilityElement = true
        accessibilityIdentifier = "page"
        accessibilityLabel = "Page"
    }

    required init?(coder: NSCoder) { fatalError("not used") }

    /// Screen points for each point of the page.
    private var scale: CGFloat { bounds.width / TrialPage.size.width }

    override func draw(_ rect: CGRect) {
        UIColor.black.setStroke()
        for stroke in saved + (recorder.map { [$0.stroke] } ?? []) {
            let path = UIBezierPath()
            for (x, y) in zip(stroke.points.x, stroke.points.y) {
                let point = CGPoint(x: CGFloat(x) / 100 * scale, y: CGFloat(y) / 100 * scale)
                // A line to where it began makes a tap show as a dot.
                if path.isEmpty { path.move(to: point) }
                path.addLine(to: point)
            }
            path.lineWidth = CGFloat(stroke.width) / 100 * scale
            path.lineCapStyle = .round
            path.lineJoinStyle = .round
            path.stroke()
        }
    }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard pen == nil, let touch = touches.first else { return }
        pen = touch
        let sinceTouch = ProcessInfo.processInfo.systemUptime - touch.timestamp
        recorder = StrokeRecorder(sample(touch), start: Date.now - sinceTouch, color: "#000000ff", width: 1.4)
        timer = .scheduledTimer(withTimeInterval: 0.5, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated { self?.send() }
        }
        setNeedsDisplay()
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard let pen, touches.contains(pen) else { return }
        // The screen refreshes less often than the pen reports, so one event can hold several samples.
        for touch in event?.coalescedTouches(for: pen) ?? [pen] {
            recorder?.add(sample(touch))
        }
        setNeedsDisplay()
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard let pen, touches.contains(pen) else { return }
        recorder?.add(sample(pen))
        send()
        if let stroke = recorder?.stroke {
            page.finish(stroke)
        }
        stop()
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard let pen, touches.contains(pen) else { return }
        page.send(recorder?.cancelled())
        stop()
    }

    private func send() {
        do {
            page.send(try recorder?.unsent())
        } catch {
            // The recorder's tests should make this impossible, so stop loudly while testing.
            assertionFailure("the core refused a stroke: \(error)")
        }
    }

    private func stop() {
        timer?.invalidate()
        (timer, recorder, pen) = (nil, nil, nil)
        setNeedsDisplay()
    }

    private func sample(_ touch: UITouch) -> PenSample {
        let place = touch.preciseLocation(in: self)
        var pencil: PenSample.Pencil?
        if touch.type == .pencil {
            pencil = .init(
                force: touch.force / touch.maximumPossibleForce, altitude: touch.altitudeAngle,
                azimuth: touch.azimuthAngle(in: self), roll: touch.rollAngle)
        }
        return PenSample(x: place.x / scale, y: place.y / scale, time: touch.timestamp, pencil: pencil)
    }
}
