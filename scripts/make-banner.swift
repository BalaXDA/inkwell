// Builds docs/images/banner.png from the logo and screenshots.
import AppKit

func image(_ name: String) -> NSImage { NSImage(contentsOfFile: "docs/images/\(name).png")! }
let width = 1600, height = 800
let rep = NSBitmapImageRep(
    bitmapDataPlanes: nil, pixelsWide: width, pixelsHigh: height, bitsPerSample: 8, samplesPerPixel: 4,
    hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
NSGradient(starting: NSColor(red: 0.04, green: 0.06, blue: 0.22, alpha: 1),
           ending: NSColor(red: 0.28, green: 0.09, blue: 0.48, alpha: 1))!
    .draw(in: NSRect(x: 0, y: 0, width: width, height: height), angle: 0)
image("logo").draw(in: NSRect(x: 80, y: 440, width: 240, height: 240))

func write(_ text: String, size: CGFloat, weight: NSFont.Weight, y: CGFloat, alpha: CGFloat = 1) {
    (text as NSString).draw(at: NSPoint(x: 110, y: y), withAttributes: [
        .font: NSFont.systemFont(ofSize: size, weight: weight),
        .foregroundColor: NSColor.white.withAlphaComponent(alpha)])
}
write("Inkwell", size: 108, weight: .bold, y: 300)
write("AI writing help on Mac and Windows", size: 36, weight: .medium, y: 240)
write("Mac:  ⌃⌥Space", size: 28, weight: .regular, y: 175, alpha: 0.75)
write("Windows:  Ctrl+Alt+Space", size: 28, weight: .regular, y: 130, alpha: 0.75)

func card(_ name: String, x: CGFloat, y: CGFloat, width: CGFloat) {
    let picture = image(name)
    let rect = NSRect(x: x, y: y, width: width, height: width * picture.size.height / picture.size.width)
    NSGraphicsContext.saveGraphicsState()
    let shadow = NSShadow()
    shadow.shadowColor = NSColor.black.withAlphaComponent(0.5)
    shadow.shadowBlurRadius = 40
    shadow.shadowOffset = NSSize(width: 0, height: -16)
    shadow.set()
    NSColor.white.setFill()
    NSBezierPath(roundedRect: rect, xRadius: 20, yRadius: 20).fill()
    NSGraphicsContext.restoreGraphicsState()
    NSGraphicsContext.saveGraphicsState()
    NSBezierPath(roundedRect: rect, xRadius: 20, yRadius: 20).addClip()
    picture.draw(in: rect)
    NSGraphicsContext.restoreGraphicsState()
}
func label(_ text: String, x: CGFloat, y: CGFloat) {
    (text as NSString).draw(at: NSPoint(x: x, y: y), withAttributes: [
        .font: NSFont.systemFont(ofSize: 24, weight: .semibold), .foregroundColor: NSColor.white])
}
label("macOS", x: 790, y: 745)
card("action-bar", x: 790, y: 440, width: 700)
label("Windows", x: 790, y: 370)
card("windows/action-bar", x: 790, y: 65, width: 700)

try rep.representation(using: .png, properties: [:])!
    .write(to: URL(fileURLWithPath: "docs/images/banner.png"))
