import Foundation
import Observation

/// A tool in the row. Add a case here only when the tool works, then give it an icon and a
/// menu in the app's Toolbar folder.
public enum Tool: String, CaseIterable, Sendable {
    case pen
}

/// Where the tools are on the screen, and whether they are hidden.
public struct ShownTools: Equatable, Sendable {
    public let place: ToolPlace
    public let isHidden: Bool

    /// The side of the page that is used. "Show tools" is always at the top, so hidden tools
    /// leave the page its full width.
    public var side: ToolPlace {
        if isHidden {
            return .top
        } else {
            return place
        }
    }
}

/// What the writer chose in the toolbar. Each choice is saved as it is made, by itself, so
/// that two windows don't undo each other's.
@MainActor @Observable
public final class ToolChoices {
    public var place: ToolPlace {
        didSet {
            saved.set(place.rawValue, forKey: Key.place)
            showWhenThePageIsFree()
        }
    }
    public var isHidden: Bool {
        didSet {
            saved.set(isHidden, forKey: Key.isHidden)
            showWhenThePageIsFree()
        }
    }
    /// The pen's color, as the shared format writes it.
    public var penColor: String {
        didSet { saved.set(penColor, forKey: Key.penColor) }
    }
    /// The pen's thickness. It is always a tenth of a millimeter the pen can have.
    public private(set) var penMillimeters: Double {
        didSet { saved.set(penMillimeters, forKey: Key.penMillimeters) }
    }
    public private(set) var inHand = Tool.pen
    /// The tool whose menu is open.
    public var openMenu: Tool?
    /// In a narrow window iPadOS shows the menu as a sheet over the lower half of the page.
    @ObservationIgnored public var menuIsSheet = false
    /// True while something touches the page.
    public private(set) var isPageBusy = false
    /// How the tools are on the screen. It follows `place` and `isHidden`, but never while
    /// something touches the page: the page moves over for the tools, and if it did that under
    /// the pen, the stroke would get a jump.
    public private(set) var shown: ShownTools

    @ObservationIgnored private let saved: UserDefaults

    private enum Key {
        static let place = "toolbar.place"
        static let isHidden = "toolbar.hidden"
        static let penColor = "toolbar.pen-color"
        static let penMillimeters = "toolbar.pen-millimeters"
    }

    /// Reads the last choices. One that is missing or makes no sense starts as the design has it.
    public init(saved: UserDefaults = .standard) {
        self.saved = saved
        let savedPlace = ToolPlace(rawValue: saved.string(forKey: Key.place) ?? "") ?? .top
        let wasHidden = saved.bool(forKey: Key.isHidden)
        place = savedPlace
        isHidden = wasHidden
        shown = ShownTools(place: savedPlace, isHidden: wasHidden)
        let color = saved.string(forKey: Key.penColor) ?? ""
        if InkColor(color) == nil {
            penColor = PenColor.all[0].hex
        } else {
            penColor = color
        }
        // Anything that isn't a number, such as text, counts as missing. Linux, where the tests
        // also run, doesn't take a whole number for a `Double`.
        let thickness = saved.object(forKey: Key.penMillimeters)
        if let number = thickness as? Double {
            penMillimeters = PenThickness.allowed(number)
        } else if let whole = thickness as? Int {
            penMillimeters = PenThickness.allowed(Double(whole))
        } else {
            penMillimeters = 0.5
        }
    }

    public var pen: PenStyle { PenStyle(color: penColor, millimeters: penMillimeters) }

    public func setPenThickness(_ millimeters: Double) {
        penMillimeters = PenThickness.allowed(millimeters)
    }

    /// The first tap takes a tool in hand. The second opens its menu.
    public func tap(_ tool: Tool) {
        if inHand == tool {
            openMenu = tool
        } else {
            inHand = tool
            openMenu = nil
        }
    }

    public func hide() {
        openMenu = nil
        isHidden = true
    }

    // MARK: The page

    /// The pen, a finger or a palm landed on the page. Whoever writes is done with the menu,
    /// but a sheet doesn't close by itself. iPadOS does close any other menu.
    public func pageWasTouched() {
        if menuIsSheet, openMenu != nil {
            openMenu = nil
        }
        if !isPageBusy {
            isPageBusy = true
        }
    }

    /// The last touch on the page is over.
    public func pageIsFree() {
        if isPageBusy {
            isPageBusy = false
            showWhenThePageIsFree()
        }
    }

    private func showWhenThePageIsFree() {
        let wanted = ShownTools(place: place, isHidden: isHidden)
        if !isPageBusy, shown != wanted {
            shown = wanted
        }
    }
}
