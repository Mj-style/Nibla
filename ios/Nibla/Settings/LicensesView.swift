import NiblaCore
import SwiftUI

/// Everything inside the app that someone else made, and its license.
struct LicensesView: View {
    let list: any LicenseList
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            List(list.licenses, id: \.item) { license in
                VStack(alignment: .leading, spacing: 4) {
                    Text(license.item)
                        .font(.headline)
                    Text(license.use)
                        .font(.footnote)
                        .foregroundStyle(.secondary)
                    Text(license.license)
                        .font(.subheadline)
                    if let source = license.source {
                        Link(destination: source) {
                            Text("Source code")
                                .frame(minHeight: 44)
                                .contentShape(Rectangle())
                        }
                        .font(.subheadline)
                    }
                }
            }
            .navigationTitle("Licenses")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                Button("Done") {
                    dismiss()
                }
            }
        }
    }
}
