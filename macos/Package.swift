// swift-tools-version: 5.9
import PackageDescription

let package = Package(
    name: "Quickbar",
    platforms: [
        .macOS(.v13),
    ],
    products: [
        .library(name: "QuickbarKit", targets: ["QuickbarKit"]),
        .executable(name: "Quickbar", targets: ["Quickbar"]),
    ],
    targets: [
        .target(
            name: "QuickbarKit",
            path: "Sources/QuickbarKit",
            linkerSettings: [
                .linkedFramework("AppKit"),
                .linkedFramework("Carbon"),
            ]
        ),
        .executableTarget(
            name: "Quickbar",
            dependencies: ["QuickbarKit"],
            path: "Sources/Quickbar",
            resources: [
                .copy("Resources"),
            ],
            linkerSettings: [
                .linkedFramework("AppKit"),
                .linkedFramework("SwiftUI"),
                .linkedFramework("Carbon"),
                .linkedFramework("QuartzCore"),
                .linkedFramework("UserNotifications"),
            ]
        ),
        .testTarget(
            name: "QuickbarKitTests",
            dependencies: ["QuickbarKit"],
            path: "Tests/QuickbarKitTests",
            resources: [
                .copy("Fixtures"),
            ]
        ),
    ]
)
