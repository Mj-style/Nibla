import NiblaCore
import SwiftUI

/// Opens the license screen. It is the only thing to see here so far, so the button says that.
struct SettingsButton: View {
    @State private var showsLicenses = false

    var body: some View {
        Button {
            showsLicenses = true
        } label: {
            // The frame is on the label, so that all of it can be tapped.
            Text("Licenses")
                .frame(minWidth: 44, minHeight: 44)
                .contentShape(Rectangle())
        }
        .sheet(isPresented: $showsLicenses) {
            LicensesView(list: AppLicenses())
        }
    }
}
