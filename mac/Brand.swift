import AppKit
import SwiftUI

struct SiraWordmark: View {
    @Environment(\.colorScheme) private var appearance

    private static let wordmarks = ["light", "dark"].reduce(into: [String: NSImage]()) { images, variant in
        if let url = Bundle.main.url(forResource: "sira-wordmark-\(variant)", withExtension: "png") {
            images[variant] = NSImage(contentsOf: url)
        }
    }

    var body: some View {
        let variant = appearance == .dark ? "dark" : "light"
        Group {
            if let image = Self.wordmarks[variant] {
                Image(nsImage: image).resizable().scaledToFit().accessibilityLabel("Sira")
            } else {
                Text("Sira")
            }
        }
        .frame(width: 106, height: 32, alignment: .leading)
    }
}

struct SiraAbout: View {
    var body: some View {
        VStack(spacing: 4) {
            Image(nsImage: NSApp.applicationIconImage)
                .resizable()
                .frame(width: 72, height: 72)
                .accessibilityHidden(true)
            SiraWordmark()
                // The supplied art leaves trailing whitespace after the lettering.
                .offset(x: 14)
            if let version = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String {
                Text("Version \(version)").foregroundStyle(.secondary)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}
