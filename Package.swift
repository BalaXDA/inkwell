// swift-tools-version:5.10
import PackageDescription

let package = Package(
    name: "Inkwell",
    platforms: [
        .macOS(.v14)
    ],
    products: [
        .library(name: "InkwellCore", targets: ["InkwellCore"]),
        .executable(name: "Inkwell", targets: ["Inkwell"])
    ],
    targets: [
        .target(
            name: "InkwellCore",
            path: "Sources/InkwellCore"
        ),
        .executableTarget(
            name: "Inkwell",
            dependencies: ["InkwellCore"],
            path: "Sources/Inkwell"
        ),
        .testTarget(
            name: "InkwellCoreTests",
            dependencies: ["InkwellCore"],
            path: "Tests/InkwellCoreTests"
        )
    ]
)
