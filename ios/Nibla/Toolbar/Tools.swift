import NiblaCore
import SwiftUI

/// What the page screen needs from the toolbar: how the pen draws now.
@MainActor
protocol Tools: AnyObject {
    var pen: PenStyle { get }
}

/// The tools of one page screen. `ToolsAround` shows them.
@MainActor
final class PlainTools: Tools {
    let choices = ToolChoices()

    var pen: PenStyle { choices.pen }
}
