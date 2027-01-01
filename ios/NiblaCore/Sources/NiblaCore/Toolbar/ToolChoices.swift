import Foundation
import Observation

/// A tool in the row. Add a case here only when the tool works, then give it an icon and a
/// menu in the app's Toolbar folder.
public enum Tool: String, CaseIterable, Sendable {
    case pen
}

/// What the writer chose in the toolbar. Each choice is saved as it is made, by itself, so
/// that two windows don't undo each other's.
@MainActor @Observable
public final class ToolChoices {
    public var place: ToolPlace {
        didSet { saved.set(place.rawValue, forKey: Key.place) }
    }
    public var isHidden: Bool {
        didSet { saved.set(isHidden, forKey: Key.isHidden) }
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
    /// True while something touches the page.
    public private(set) var isPageBusy = false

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
        place = ToolPlace(rawValue: saved.string(forKey: Key.place) ?? "") ?? .top
        isHidden = saved.bool(forKey: Key.isHidden)
        let color = saved.string(forKey: Key.penColor) ?? ""
        if InkColor(color) == nil {
            penColor = PenColor.all[0].hex
        } else {
            penColor = color
        }
        if saved.object(forKey: Key.penMillimeters) == nil {
            penMillimeters = 0.5
        } else {
            penMillimeters = PenThickness.allowed(saved.double(forKey: Key.penMillimeters))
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

    /// The pen, a finger or a palm landed on the page.
    public func pageWasTouched() {
        if !isPageBusy {
            isPageBusy = true
        }
    }

    /// The last touch on the page is over.
    public func pageIsFree() {
        if isPageBusy {
            isPageBusy = false
        }
    }
}
