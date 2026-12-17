import AppKit
import Foundation

enum AppResources {
    /// Resolve a packaged resource URL.
    /// Order: Contents/Resources (top-level copy) → Quickbar_Quickbar.bundle/Resources → Bundle.module (dev).
    static func url(forResource name: String, withExtension ext: String?) -> URL? {
        if let url = Bundle.main.url(forResource: name, withExtension: ext) {
            return url
        }

        let bundleName = "Quickbar_Quickbar.bundle"
        let candidates: [URL] = [
            Bundle.main.bundleURL
                .appendingPathComponent("Contents/Resources/\(bundleName)", isDirectory: true),
            Bundle.main.bundleURL
                .appendingPathComponent(bundleName, isDirectory: true),
        ]
        for bundleURL in candidates {
            if let bundle = Bundle(url: bundleURL) {
                if let url = bundle.url(forResource: name, withExtension: ext) {
                    return url
                }
                // Some layouts nest Resources/Resources
                let nested = bundleURL
                    .appendingPathComponent("Contents/Resources", isDirectory: true)
                    .appendingPathComponent(ext.map { "\(name).\($0)" } ?? name)
                if FileManager.default.fileExists(atPath: nested.path) {
                    return nested
                }
                let flat = bundleURL
                    .appendingPathComponent("Resources", isDirectory: true)
                    .appendingPathComponent(ext.map { "\(name).\($0)" } ?? name)
                if FileManager.default.fileExists(atPath: flat.path) {
                    return flat
                }
            }
        }

        if let url = Bundle.module.url(forResource: name, withExtension: ext) {
            return url
        }
        return nil
    }

    static func trayImage() -> NSImage? {
        guard let url = url(forResource: "tray-template", withExtension: "png") else {
            return nil
        }
        let img = NSImage(contentsOf: url)
        img?.isTemplate = true
        return img
    }
}
