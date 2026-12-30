import NiblaCore
import SwiftUI

/// The canvas as a SwiftUI view.
struct InkCanvas: UIViewRepresentable {
    let page: any InkTarget
    let tools: any Tools
    let paper: any PaperPainting

    func makeUIView(context: Context) -> InkView {
        InkView(page: page, tools: tools, paper: paper)
    }

    func updateUIView(_ view: InkView, context: Context) {
        view.paper = paper
        view.saved = page.strokes
    }
}
