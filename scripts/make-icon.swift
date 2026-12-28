// Draws the menu-bar template icon (a paper boat, like the app icon) as PNGs.
// Usage: swift scripts/make-icon.swift resources
// Output: tray.png (18x18), tray@2x.png (36x36). Black on transparent; macOS tints template images.
import CoreGraphics
import Foundation
import ImageIO
import UniformTypeIdentifiers

let outDir = CommandLine.arguments.count > 1 ? CommandLine.arguments[1] : "resources"
let points: CGFloat = 18
let farSideAlpha: CGFloat = 0.5

func render(scale: CGFloat, to path: String) {
    let px = Int(points * scale)
    let ctx = CGContext(
        data: nil, width: px, height: px, bitsPerComponent: 8, bytesPerRow: 0,
        space: CGColorSpaceCreateDeviceRGB(),
        bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
    ctx.scaleBy(x: scale, y: scale)

    // Points from the top left, in the app icon's proportions. Each side of the fold is one shade, as in
    // the app icon: template images keep their alpha. The gap parts sail from hull, which share a shade.
    func fill(_ corners: [(CGFloat, CGFloat)], alpha: CGFloat) {
        ctx.setFillColor(CGColor(red: 0, green: 0, blue: 0, alpha: alpha))
        ctx.addLines(between: corners.map { CGPoint(x: $0.0, y: points - $0.1) })
        ctx.closePath()
        ctx.fillPath()
    }
    let sail: [(CGFloat, CGFloat)] = [(9, 2), (9, 9), (4.9, 9)]
    let hull: [(CGFloat, CGFloat)] = [(0.5, 8.25), (5, 10), (9, 10), (9, 15.5), (4.25, 15.5)]
    for side in [sail, hull] {
        fill(side, alpha: 1)
        fill(side.map { (points - $0.0, $0.1) }, alpha: farSideAlpha)
    }

    let img = ctx.makeImage()!
    let url = URL(fileURLWithPath: path) as CFURL
    let dest = CGImageDestinationCreateWithURL(url, UTType.png.identifier as CFString, 1, nil)!
    CGImageDestinationAddImage(dest, img, nil)
    precondition(CGImageDestinationFinalize(dest), "failed to write \(path)")
    print("wrote \(path) (\(px)x\(px))")
}

render(scale: 1, to: "\(outDir)/tray.png")
render(scale: 2, to: "\(outDir)/tray@2x.png")
