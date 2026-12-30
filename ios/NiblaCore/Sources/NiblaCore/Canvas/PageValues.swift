import Foundation

/// The size of a page, in points.
public struct PageSize: Equatable, Sendable {
    public var width, height: Double

    public init(width: Double, height: Double) {
        self.width = width
        self.height = height
    }

    /// US Letter.
    public static let letter = PageSize(width: 612, height: 792)

    /// Reads a page's `size` field, which counts in hundredths of a point. A page with no
    /// edges, or a size that makes no sense, is shown as Letter.
    public static func of(_ json: String?) -> PageSize {
        guard let fields = object(json), let width = fields["width"] as? Double, let height = fields["height"] as? Double,
            width > 0, height > 0
        else {
            return .letter
        }
        return PageSize(width: width / 100, height: height / 100)
    }
}

/// A color of the shared format, `#rrggbbaa`, with each part from 0 to 1.
public struct InkColor: Equatable, Sendable {
    public var red, green, blue, alpha: Double

    public init(red: Double, green: Double, blue: Double, alpha: Double) {
        self.red = red
        self.green = green
        self.blue = blue
        self.alpha = alpha
    }

    public init?(_ hex: String) {
        let digits = hex.dropFirst()
        guard hex.hasPrefix("#"), digits.count == 8, digits.allSatisfy(\.isHexDigit),
            let value = UInt32(digits, radix: 16)
        else {
            return nil
        }
        func part(_ shift: UInt32) -> Double {
            Double((value >> shift) & 0xff) / 255
        }
        self.init(red: part(24), green: part(16), blue: part(8), alpha: part(0))
    }
}

/// The fields of a JSON object, or nothing if the text isn't one.
func object(_ json: String?) -> [String: Any]? {
    guard let json else { return nil }
    return (try? JSONSerialization.jsonObject(with: Data(json.utf8))) as? [String: Any]
}
