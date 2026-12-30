import XCTest

@testable import NiblaCore

final class PDFTests: XCTestCase {
    func testWhatLiesUnderTheInkIsReadFromThePaper() {
        XCTAssertEqual(PaperSource.of(##"{"kind":"plain","color":"#fffdf8ff","pattern":"blank"}"##), .plain(color: "#fffdf8ff"))
        let file = String(repeating: "0f", count: 32)
        XCTAssertEqual(PaperSource.of(#"{"kind":"file","file":"\#(file)","page":12}"#), .file(fingerprint: file, page: 12))
        XCTAssertEqual(PaperSource.of(#"{"kind":"hologram"}"#), .unknown)
        XCTAssertEqual(PaperSource.of("not json"), .unknown)
        XCTAssertEqual(PaperSource.of(nil), .unknown)
    }
}
