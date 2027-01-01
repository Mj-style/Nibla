import NiblaCore
import SwiftUI

/// The pen's menu: a sample line, the thickness and 12 colors.
struct PenMenu: View {
    let choices: ToolChoices

    private let columns = Array(repeating: GridItem(.flexible(minimum: 44), spacing: 0), count: 6)

    var body: some View {
        // With large text the menu can be taller than the screen.
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                Text("Pen")
                    .font(.headline)
                    .accessibilityAddTraits(.isHeader)
                sample
                thickness
                LazyVGrid(columns: columns, spacing: 0) {
                    ForEach(PenColor.all) { color in
                        ColorButton(color: color, choices: choices)
                    }
                }
            }
            .padding(16)
        }
        .scrollBounceBehavior(.basedOnSize)
        .frame(minWidth: 296, idealWidth: 320)
        .background(Color.toolMenu)
        // In a narrow window iPadOS shows the menu as a sheet.
        .presentationDetents([.medium, .large])
    }

    /// The pen's own line on white, because the page is white in the dark too.
    private var sample: some View {
        SampleLoops()
            .stroke(Color(ink: choices.penColor), style: StrokeStyle(lineWidth: choices.pen.width, lineCap: .round, lineJoin: .round))
            .frame(maxWidth: .infinity)
            .frame(height: 68)
            .background(.white, in: RoundedRectangle(cornerRadius: 14))
            .overlay { RoundedRectangle(cornerRadius: 14).stroke(Color.toolLine) }
            .accessibilityHidden(true)
    }

    private var thickness: some View {
        VStack(alignment: .leading, spacing: 4) {
            ViewThatFits(in: .horizontal) {
                HStack {
                    Text("Thickness")
                    Spacer()
                    amount
                }
                VStack(alignment: .leading) {
                    Text("Thickness")
                    amount
                }
            }
            .accessibilityHidden(true)
            Slider(value: millimeters, in: PenThickness.range) {
                Text("Thickness")
            }
            .tint(.toolAccent)
            .frame(minHeight: 44)
            .accessibilityValue(inWords(choices.penMillimeters))
        }
    }

    private var amount: some View {
        Text(shown(choices.penMillimeters))
            .monospacedDigit()
            .foregroundStyle(Color.toolLabel2)
    }

    private var millimeters: Binding<Double> {
        Binding {
            choices.penMillimeters
        } set: { value in
            choices.setPenThickness(value)
        }
    }
}

/// A row of loops, like the ones people draw to try a pen.
private struct SampleLoops: Shape {
    func path(in rect: CGRect) -> Path {
        var path = Path()
        // Drawn on 292 by 68, as in the design, then centered.
        let left = rect.midX - 146
        let top = rect.midY - 34
        for step in 0...160 {
            let along = Double(step) / 160
            let turn = along * 5 * 2 * Double.pi
            let point = CGPoint(
                x: left + 28 + along * 236.8 - 11 * sin(turn),
                y: top + 34 + (17 - along * 7.7) * cos(turn))
            if step == 0 {
                path.move(to: point)
            } else {
                path.addLine(to: point)
            }
        }
        return path
    }
}
