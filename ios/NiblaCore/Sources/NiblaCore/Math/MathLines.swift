/// Something that holds lines of math. Nothing is calculated from them yet.
public protocol MathLines {
    var mathLines: [Entry] { get }
}

extension Page: MathLines {
    public var mathLines: [Entry] {
        list(list: .lines)
    }
}
