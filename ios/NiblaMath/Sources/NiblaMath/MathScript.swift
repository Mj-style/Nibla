import Foundation

/// The JavaScript that one engine runs.
struct MathScript: Sendable {
    /// Gives the code of the bundle. It is called away from the main thread.
    let code: @Sendable () throws -> String
    /// A JavaScript function that is given `newId` and `onError`, and gives back the function that
    /// answers questions. Questions and answers are texts.
    let ask: String
    /// Makes the id of each hint, because JavaScriptCore has no crypto.randomUUID.
    var newId: @Sendable () -> String = { UUID().uuidString.lowercased() }

    static let askChecker = """
        (newId, onError) => {
          const options = { newId, onError: (error) => onError(String(error)) };
          return (job, text, line) => {
            if (job === 'line') {
              return JSON.stringify(NiblaChecker.checkLine(JSON.parse(text), line, options));
            }
            return JSON.stringify(NiblaChecker.check(JSON.parse(text), options));
          };
        }
        """

    static let askCalculator = """
        () => (text) => JSON.stringify(NiblaCalculator.calculate(JSON.parse(text)))
        """

    static func reading(_ file: URL, ask: String) -> MathScript {
        MathScript(code: { try String(contentsOf: file, encoding: .utf8) }, ask: ask)
    }
}
