import NiblaCore
import SwiftUI

/// What the page screen needs from the toolbar: how the pen draws now, and the bar to show.
@MainActor
protocol Tools: AnyObject {
    var pen: PenStyle { get }
    associatedtype Bar: View
    @ViewBuilder var bar: Bar { get }
}

/// One thin black pen. There is nothing to choose yet, so no bar shows.
final class PlainTools: Tools {
    let pen = PenStyle.standard

    var bar: some View {
        EmptyView()
    }
}
