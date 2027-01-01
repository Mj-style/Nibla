#if canImport(UIKit)
import SwiftUI
import UIKit

extension View {
    /// Shows a tool's menu, and lets touches on the page through to it. Normally iPadOS takes
    /// the first touch beside a menu to close it, and the stroke that began with it is lost.
    /// Here `PageWatch` closes the menu, while the page draws the stroke.
    ///
    /// `isPage` knows the views that take ink. A touch on anything else only closes the menu.
    public func toolMenu<Menu: View>(
        isPresented: Binding<Bool>, arrowEdge: Edge, isPage: @escaping @MainActor (UIView) -> Bool,
        @ViewBuilder menu: @escaping () -> Menu
    ) -> some View {
        modifier(ToolMenu(isPresented: isPresented, arrowEdge: arrowEdge, isPage: isPage, menu: menu))
    }
}

private struct ToolMenu<Menu: View>: ViewModifier {
    let isPresented: Binding<Bool>
    let arrowEdge: Edge
    let isPage: @MainActor (UIView) -> Bool
    let menu: () -> Menu
    /// Read here and not in the menu, because a popover always counts as narrow inside.
    @Environment(\.horizontalSizeClass) private var width

    func body(content: Content) -> some View {
        content.popover(isPresented: isPresented, arrowEdge: arrowEdge) {
            menu()
                .background { PageOpening(isPage: isPage) }
                .presentationBackgroundInteraction(behind)
        }
    }

    /// In a narrow window the menu is a sheet. While it covers only the lower half, the page
    /// above it can be written on. A sheet has no list of views to let touches through to.
    private var behind: PresentationBackgroundInteraction {
        if width == .compact {
            return .enabled(upThrough: .medium)
        } else {
            return .automatic
        }
    }
}

/// Sits in a popover and tells it which views still get their touches.
private struct PageOpening: UIViewRepresentable {
    let isPage: @MainActor (UIView) -> Bool

    func makeUIView(context: Context) -> PageOpeningView {
        PageOpeningView(isPage: isPage)
    }

    func updateUIView(_ view: PageOpeningView, context: Context) {}
}

private final class PageOpeningView: UIView {
    private let isPage: @MainActor (UIView) -> Bool

    init(isPage: @escaping @MainActor (UIView) -> Bool) {
        self.isPage = isPage
        super.init(frame: .zero)
        isUserInteractionEnabled = false
    }

    required init?(coder: NSCoder) { fatalError("not used") }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        letThePageThrough()
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        letThePageThrough()
    }

    private func letThePageThrough() {
        guard let window else { return }
        var responder: UIResponder? = self
        while let one = responder {
            if let popover = (one as? UIViewController)?.popoverPresentationController {
                popover.passthroughViews = pages(in: window)
                return
            }
            responder = one.next
        }
    }

    private func pages(in view: UIView) -> [UIView] {
        if isPage(view) {
            return [view]
        }
        var found: [UIView] = []
        for part in view.subviews {
            found += pages(in: part)
        }
        return found
    }
}
#endif
