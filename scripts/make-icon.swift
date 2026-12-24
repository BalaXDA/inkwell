// Builds Resources/AppIcon.iconset and docs/images/logo.png from
// Resources/logo-source.png. Run: swift scripts/make-icon.swift
import AppKit

let folder = URL(fileURLWithPath: "Resources/AppIcon.iconset")
try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
let source = NSImage(contentsOfFile: "Resources/logo-source.png")!
    .cgImage(forProposedRect: nil, context: nil, hints: nil)!
// The rounded tile inside the artwork, without its white surround.
let tile = source.cropping(to: CGRect(x: 120, y: 102, width: 1010, height: 1010))!

func draw(_ pixels: Int) -> Data {
    let size = CGFloat(pixels)
    let context = CGContext(
        data: nil, width: pixels, height: pixels, bitsPerComponent: 8, bytesPerRow: 0,
        space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
    context.interpolationQuality = .high
    let rect = CGRect(x: size * 0.098, y: size * 0.098, width: size * 0.804, height: size * 0.804)
    context.addPath(CGPath(roundedRect: rect.insetBy(dx: size * 0.008, dy: size * 0.008),
                           cornerWidth: rect.width * 0.235, cornerHeight: rect.width * 0.235, transform: nil))
    context.clip()
    context.draw(tile, in: rect)
    return NSBitmapImageRep(cgImage: context.makeImage()!).representation(using: .png, properties: [:])!
}

for points in [16, 32, 128, 256, 512] {
    try draw(points).write(to: folder.appendingPathComponent("icon_\(points)x\(points).png"))
    try draw(points * 2).write(to: folder.appendingPathComponent("icon_\(points)x\(points)@2x.png"))
}
try draw(512).write(to: URL(fileURLWithPath: "docs/images/logo.png"))
