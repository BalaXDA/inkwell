// Draws Resources/AppIcon.iconset. Run: swift scripts/make-icon.swift
import AppKit

let folder = URL(fileURLWithPath: "Resources/AppIcon.iconset")
try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)

func draw(_ pixels: Int) -> Data {
    let rep = NSBitmapImageRep(
        bitmapDataPlanes: nil, pixelsWide: pixels, pixelsHigh: pixels, bitsPerSample: 8,
        samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB,
        bytesPerRow: 0, bitsPerPixel: 0)!
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
    let size = CGFloat(pixels)
    let tile = NSRect(x: size * 0.1, y: size * 0.1, width: size * 0.8, height: size * 0.8)
    NSGradient(starting: NSColor(red: 0.12, green: 0.16, blue: 0.42, alpha: 1),
               ending: NSColor(red: 0.30, green: 0.42, blue: 0.95, alpha: 1))!
        .draw(in: NSBezierPath(roundedRect: tile, xRadius: size * 0.18, yRadius: size * 0.18), angle: 90)

    // An ink drop.
    let drop = NSBezierPath()
    drop.move(to: NSPoint(x: size * 0.5, y: size * 0.76))
    drop.curve(to: NSPoint(x: size * 0.5, y: size * 0.24),
               controlPoint1: NSPoint(x: size * 0.82, y: size * 0.42), controlPoint2: NSPoint(x: size * 0.73, y: size * 0.24))
    drop.curve(to: NSPoint(x: size * 0.5, y: size * 0.76),
               controlPoint1: NSPoint(x: size * 0.27, y: size * 0.24), controlPoint2: NSPoint(x: size * 0.18, y: size * 0.42))
    NSColor.white.setFill()
    drop.fill()
    NSGraphicsContext.restoreGraphicsState()
    return rep.representation(using: .png, properties: [:])!
}

for points in [16, 32, 128, 256, 512] {
    try draw(points).write(to: folder.appendingPathComponent("icon_\(points)x\(points).png"))
    try draw(points * 2).write(to: folder.appendingPathComponent("icon_\(points)x\(points)@2x.png"))
}
