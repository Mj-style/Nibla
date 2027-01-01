#if canImport(UIKit)
import SwiftUI
import UIKit
import UIKit.UIGestureRecognizerSubclass

/// Tells the tools while something touches the page, so that they can wait for it.
///
/// Put it behind the page. It only looks on: no touch is taken from the page or delayed.
public struct PageWatch: UIViewRepresentable {
    private let choices: ToolChoices
    private let isPage: @MainActor (UIView) -> Bool

    /// `isPage` knows the views that take ink.
    public init(choices: ToolChoices, isPage: @escaping @MainActor (UIView) -> Bool) {
        self.choices = choices
        self.isPage = isPage
    }

    public func makeUIView(context: Context) -> UIView {
        Lookout(watch: PageTouches(choices: choices, isPage: isPage))
    }

    public func updateUIView(_ view: UIView, context: Context) {}
}

/// Stands in the window only to find it. The window hears of a touch before the page does.
private final class Lookout: UIView {
    private let watch: PageTouches

    init(watch: PageTouches) {
        self.watch = watch
        super.init(frame: .zero)
        isUserInteractionEnabled = false
    }

    required init?(coder: NSCoder) { fatalError("not used") }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        watch.view?.removeGestureRecognizer(watch)
        watch.forget()
        window?.addGestureRecognizer(watch)
    }
}

/// Follows every touch on the page, and never recognizes a gesture.
final class PageTouches: UIGestureRecognizer, UIGestureRecognizerDelegate {
    /// How long a pencil's late corrections may take, as in `PenTouches`. They come with a
    /// place on the screen, so the page has to stay where it is until then.
    static let patience = 1.0

    private let choices: ToolChoices
    private let isPage: @MainActor (UIView) -> Bool
    private var down: Set<ObjectIdentifier> = []
    private var hadPencil = false
    private var waiting: Task<Void, Never>?

    init(choices: ToolChoices, isPage: @escaping @MainActor (UIView) -> Bool) {
        self.choices = choices
        self.isPage = isPage
        super.init(target: nil, action: nil)
        cancelsTouchesInView = false
        delaysTouchesBegan = false
        delaysTouchesEnded = false
        delegate = self
    }

    func gestureRecognizer(_ recognizer: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool {
        guard let view = touch.view else { return false }
        return isPage(view)
    }

    // Another gesture must not stop this one halfway through a stroke, nor the other way round.
    override func canPrevent(_ other: UIGestureRecognizer) -> Bool { false }
    override func canBePrevented(by other: UIGestureRecognizer) -> Bool { false }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent) {
        // In case the end of an older one never came. Or the tools would wait for it for ever.
        keepOnlyWhatIsDown(in: event)
        for touch in touches {
            down.insert(ObjectIdentifier(touch))
            if touch.type == .pencil {
                hadPencil = true
            }
        }
        waiting?.cancel()
        waiting = nil
        choices.pageWasTouched()
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent) {
        lift(touches, event)
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent) {
        lift(touches, event)
    }

    /// UIKit calls this when the touches are over, however they ended.
    override func reset() {
        super.reset()
        if !down.isEmpty {
            down = []
            leave()
        }
    }

    private func keepOnlyWhatIsDown(in event: UIEvent) {
        var alive: Set<ObjectIdentifier> = []
        for touch in event.allTouches ?? [] where touch.phase != .ended && touch.phase != .cancelled {
            alive.insert(ObjectIdentifier(touch))
        }
        down.formIntersection(alive)
    }

    private func lift(_ touches: Set<UITouch>, _ event: UIEvent) {
        keepOnlyWhatIsDown(in: event)
        for touch in touches {
            down.remove(ObjectIdentifier(touch))
        }
        if down.isEmpty {
            leave()
            // The next touch starts a new round.
            state = .failed
        }
    }

    private func leave() {
        if hadPencil {
            waiting?.cancel()
            waiting = Task { [weak self] in
                try? await Task.sleep(for: .seconds(Self.patience))
                if !Task.isCancelled {
                    self?.forget()
                }
            }
        } else {
            forget()
        }
    }

    /// Nothing touches the page any more.
    func forget() {
        waiting?.cancel()
        waiting = nil
        down = []
        hadPencil = false
        choices.pageIsFree()
    }
}
#endif
