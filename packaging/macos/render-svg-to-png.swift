// Rasterises an SVG file to a square PNG with AppKit (the Mac's own renderer).
// Usage: swift render-svg-to-png.swift INPUT.svg OUTPUT.png [SIZE]
import AppKit

let args = CommandLine.arguments
guard args.count >= 3 else {
    print("usage: render-svg-to-png.swift INPUT.svg OUTPUT.png [SIZE]")
    exit(2)
}
let size = args.count >= 4 ? Int(args[3]) ?? 1024 : 1024
guard let image = NSImage(contentsOfFile: args[1]) else {
    print("cannot read \(args[1])")
    exit(1)
}
guard let rep = NSBitmapImageRep(
    bitmapDataPlanes: nil, pixelsWide: size, pixelsHigh: size, bitsPerSample: 8,
    samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB,
    bytesPerRow: 0, bitsPerPixel: 0) else {
    print("cannot create bitmap")
    exit(1)
}
NSGraphicsContext.saveGraphicsState()
NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
NSColor.clear.set()
NSRect(x: 0, y: 0, width: size, height: size).fill()
image.draw(in: NSRect(x: 0, y: 0, width: size, height: size), from: .zero,
           operation: .sourceOver, fraction: 1)
NSGraphicsContext.restoreGraphicsState()
guard let png = rep.representation(using: .png, properties: [:]) else {
    print("cannot encode PNG")
    exit(1)
}
try png.write(to: URL(fileURLWithPath: args[2]))
