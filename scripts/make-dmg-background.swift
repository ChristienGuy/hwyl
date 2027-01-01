// Draws the background of the DMG's window: onboarding's water and boat in the light theme, and an arrow
// from Hwyl to Applications. Finder puts the icons on top, where scripts/dmg-layout.py says.
// Usage: swift scripts/make-dmg-background.swift resources/dmg/background.tiff
// Output: one TIFF with a 1x and a 2x image, of which Finder picks the sharper where it can.
import CoreGraphics
import Foundation
import ImageIO
import UniformTypeIdentifiers

let out = CommandLine.arguments.count > 1 ? CommandLine.arguments[1] : "resources/dmg/background.tiff"
// Points from the top left. The size and the arrow's middle agree with scripts/dmg-layout.py.
let size = CGSize(width: 640, height: 400)
let arrowAt = CGPoint(x: 320, y: 130)
let boatAt: CGFloat = 370
let boatScale: CGFloat = 1.2
let srgb = CGColorSpace(name: CGColorSpace.sRGB)!

func color(_ hex: Int) -> CGColor {
    let part = { (shift: Int) in CGFloat(hex >> shift & 0xff) / 255 }
    return CGColor(colorSpace: srgb, components: [part(16), part(8), part(0), 1])!
}

// Colours from crates/kit/src/theme.rs, shapes from crates/kit/src/sea.rs.
let paper = color(0xfcfaf8)
let ink = color(0x1f191c)

struct Band {
    let level, height, length, phase: CGFloat
    let left, right: Int

    func y(at x: CGFloat) -> CGFloat { level - height * sin(x / length * 2 * .pi + phase) }
}
let back = Band(level: 282, height: 8, length: 380, phase: 0, left: 0xfff0e4, right: 0xffe8e6)
let middle = Band(level: 296, height: 7, length: 320, phase: 0.9, left: 0xffe5d3, right: 0xffd9da)
let front = Band(level: 334, height: 5.5, length: 420, phase: 2.6, left: 0xffd8c0, right: 0xfcc8d2)

// Sail, then hull, each whole and then its shaded half over it, so that no gap shows between the two.
let boat: [(Int, [(CGFloat, CGFloat)])] = [
    (0xff9a76, [(20, 0), (31, 20), (9, 20)]),
    (0xf0728a, [(20, 0), (31, 20), (20, 20)]),
    (0xffb497, [(0, 14), (10, 18.5), (30, 18.5), (40, 14), (30.5, 34), (9.5, 34)]),
    (0xf78d8d, [(40, 14), (30, 18.5), (20, 18.5), (20, 34), (30.5, 34)]),
]

func draw(_ band: Band, in ctx: CGContext) {
    ctx.saveGState()
    ctx.move(to: CGPoint(x: 0, y: size.height))
    for x in stride(from: 0, through: size.width, by: 2) {
        ctx.addLine(to: CGPoint(x: x, y: band.y(at: x)))
    }
    ctx.addLine(to: CGPoint(x: size.width, y: size.height))
    ctx.clip()
    let gradient = CGGradient(
        colorsSpace: srgb, colors: [color(band.left), color(band.right)] as CFArray, locations: nil)!
    ctx.drawLinearGradient(gradient, start: .zero, end: CGPoint(x: size.width, y: 0), options: [])
    ctx.restoreGState()
}

func drawBoat(in ctx: CGContext) {
    ctx.saveGState()
    // The middle band hides its keel, 3 points down.
    ctx.translateBy(x: boatAt - 20 * boatScale, y: middle.y(at: boatAt) + 1 - 31 * boatScale)
    ctx.scaleBy(x: boatScale, y: boatScale)
    for (shade, corners) in boat {
        ctx.setFillColor(color(shade))
        ctx.addLines(between: corners.map { CGPoint(x: $0.0, y: $0.1) })
        ctx.fillPath()
    }
    ctx.restoreGState()
}

func drawArrow(in ctx: CGContext) {
    let (x, y) = (arrowAt.x, arrowAt.y)
    ctx.setStrokeColor(ink)
    ctx.setLineWidth(4)
    ctx.setLineCap(.round)
    ctx.setLineJoin(.round)
    ctx.move(to: CGPoint(x: x - 22, y: y))
    ctx.addLine(to: CGPoint(x: x + 22, y: y))
    ctx.addLines(between: [CGPoint(x: x + 6, y: y - 16), CGPoint(x: x + 22, y: y), CGPoint(x: x + 6, y: y + 16)])
    ctx.strokePath()
}

func render(scale: CGFloat) -> CGImage {
    let ctx = CGContext(
        data: nil, width: Int(size.width * scale), height: Int(size.height * scale), bitsPerComponent: 8,
        bytesPerRow: 0, space: srgb, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)!
    ctx.translateBy(x: 0, y: size.height * scale)
    ctx.scaleBy(x: scale, y: -scale)
    ctx.setFillColor(paper)
    ctx.fill(CGRect(origin: .zero, size: size))
    draw(back, in: ctx)
    drawBoat(in: ctx)
    draw(middle, in: ctx)
    draw(front, in: ctx)
    drawArrow(in: ctx)
    return ctx.makeImage()!
}

let url = URL(fileURLWithPath: out) as CFURL
let dest = CGImageDestinationCreateWithURL(url, UTType.tiff.identifier as CFString, 2, nil)!
for scale: CGFloat in [1, 2] {
    // The resolution is what makes the second the 2x of the first, and not a larger picture.
    let properties: [CFString: Any] = [
        kCGImagePropertyDPIWidth: 72 * scale, kCGImagePropertyDPIHeight: 72 * scale,
        kCGImagePropertyTIFFDictionary: [kCGImagePropertyTIFFCompression: 5],
    ]
    CGImageDestinationAddImage(dest, render(scale: scale), properties as CFDictionary)
}
precondition(CGImageDestinationFinalize(dest), "failed to write \(out)")
print("wrote \(out)")
