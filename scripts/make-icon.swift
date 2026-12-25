// Draws the menu-bar template icon (a paper boat, like the app icon) as PNGs.
// Usage: swift scripts/make-icon.swift resources
// Output: tray.png (18x18), tray@2x.png (36x36). Black on transparent; macOS tints template images.
import CoreGraphics
import Foundation
import ImageIO
import UniformTypeIdentifiers

let outDir = CommandLine.arguments.count > 1 ? CommandLine.arguments[1] : "resources"
let points: CGFloat = 18

func render(scale: CGFloat, to path: String) {
    let px = Int(points * scale)
    let ctx = CGContext(
        data: nil, width: px, height: px, bitsPerComponent: 8, bytesPerRow: 0,
        space: CGColorSpaceCreateDeviceRGB(),
        bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
    ctx.scaleBy(x: scale, y: scale)
    ctx.setFillColor(CGColor(red: 0, green: 0, blue: 0, alpha: 1))

    // Points from the top left. The gaps are the folds; without them it is a blob at 18 pt.
    func fill(_ corners: [(CGFloat, CGFloat)]) {
        ctx.addLines(between: corners.map { CGPoint(x: $0.0, y: points - $0.1) })
        ctx.closePath()
        ctx.fillPath()
    }
    fill([(8.5, 2), (8.5, 8), (5.2, 8)])                                          // Sail, left
    fill([(9.5, 2), (9.5, 8), (12.8, 8)])                                         // Sail, right
    fill([(0.5, 7), (4.8, 9), (13.2, 9), (17.5, 7), (13.5, 15.5), (4.5, 15.5)])   // Hull

    let img = ctx.makeImage()!
    let url = URL(fileURLWithPath: path) as CFURL
    let dest = CGImageDestinationCreateWithURL(url, UTType.png.identifier as CFString, 1, nil)!
    CGImageDestinationAddImage(dest, img, nil)
    precondition(CGImageDestinationFinalize(dest), "failed to write \(path)")
    print("wrote \(path) (\(px)x\(px))")
}

render(scale: 1, to: "\(outDir)/tray.png")
render(scale: 2, to: "\(outDir)/tray@2x.png")
