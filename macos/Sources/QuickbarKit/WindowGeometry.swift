import Foundation

public struct WindowGeometry: Codable, Equatable, Sendable {
    public var x: Double
    public var y: Double
    public var width: Double
    public var height: Double

    public init(x: Double, y: Double, width: Double, height: Double) {
        self.x = x
        self.y = y
        self.width = width
        self.height = height
    }
}

public struct WindowStateFile: Codable, Equatable, Sendable {
    public var settings: WindowGeometry?

    public init(settings: WindowGeometry? = nil) {
        self.settings = settings
    }
}

public enum WindowGeometryStore {
    public static let defaultWidth: Double = 920
    public static let defaultHeight: Double = 720
    public static let minWidth: Double = Double(SettingsLayoutLogic.windowMinWidth)
    public static let minHeight: Double = Double(SettingsLayoutLogic.windowMinHeight)

    public static func clamp(
        _ geo: WindowGeometry,
        monX: Double,
        monY: Double,
        monW: Double,
        monH: Double
    ) -> WindowGeometry {
        var g = geo
        g.width = min(max(g.width, minWidth), max(monW, minWidth))
        g.height = min(max(g.height, minHeight), max(monH, minHeight))
        let maxX = monX + max(monW - g.width, 0)
        let maxY = monY + max(monH - g.height, 0)
        g.x = min(max(g.x, monX), max(maxX, monX))
        g.y = min(max(g.y, monY), max(maxY, monY))
        return g
    }

    public static func defaultCentered(
        monX: Double,
        monY: Double,
        monW: Double,
        monH: Double
    ) -> WindowGeometry {
        let width = min(defaultWidth, max(monW, minWidth))
        let height = min(defaultHeight, max(monH, minHeight))
        return clamp(
            WindowGeometry(
                x: monX + (monW - width) / 2,
                y: monY + (monH - height) / 2,
                width: width,
                height: height
            ),
            monX: monX,
            monY: monY,
            monW: monW,
            monH: monH
        )
    }

    public static func load(from url: URL = QuickbarPaths.windowStatePath()) -> WindowStateFile {
        guard let data = try? Data(contentsOf: url) else { return WindowStateFile() }
        return (try? JSONDecoder().decode(WindowStateFile.self, from: data)) ?? WindowStateFile()
    }

    public static func save(_ state: WindowStateFile, to url: URL = QuickbarPaths.windowStatePath()) throws {
        let dir = url.deletingLastPathComponent()
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let data = try JSONEncoder().encode(state)
        let tmp = url.appendingPathExtension("tmp")
        try data.write(to: tmp, options: .atomic)
        if FileManager.default.fileExists(atPath: url.path) {
            _ = try? FileManager.default.removeItem(at: url)
        }
        try FileManager.default.moveItem(at: tmp, to: url)
    }

    public static func saveSettings(_ geo: WindowGeometry, to url: URL = QuickbarPaths.windowStatePath()) throws {
        var state = load(from: url)
        state.settings = geo
        try save(state, to: url)
    }
}
