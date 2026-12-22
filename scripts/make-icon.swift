// Draws Helm's menu-bar template icon (a ship's wheel) as PNGs.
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
    ctx.setStrokeColor(CGColor(red: 0, green: 0, blue: 0, alpha: 1))
    ctx.setLineCap(.round)

    let c = CGPoint(x: points / 2, y: points / 2)
    let ring: CGFloat = 5.4      // rim radius
    let reach: CGFloat = 8.2     // spoke/handle tip radius
    let spokes = 8

    // Rim
    ctx.setLineWidth(1.6)
    ctx.addEllipse(in: CGRect(x: c.x - ring, y: c.y - ring, width: ring * 2, height: ring * 2))
    ctx.strokePath()

    // Spokes, running through the rim into handles
    for i in 0..<spokes {
        let a = CGFloat(i) * (2 * .pi / CGFloat(spokes)) + .pi / 8
        let dir = CGPoint(x: cos(a), y: sin(a))
        ctx.setLineWidth(1.3)
        ctx.move(to: CGPoint(x: c.x + dir.x * 1.8, y: c.y + dir.y * 1.8))
        ctx.addLine(to: CGPoint(x: c.x + dir.x * (reach - 0.9), y: c.y + dir.y * (reach - 0.9)))
        ctx.strokePath()
        // Handle knob
        let k = CGPoint(x: c.x + dir.x * (reach - 0.9), y: c.y + dir.y * (reach - 0.9))
        let r: CGFloat = 0.95
        ctx.fillEllipse(in: CGRect(x: k.x - r, y: k.y - r, width: r * 2, height: r * 2))
    }

    // Hub
    let hub: CGFloat = 2.0
    ctx.fillEllipse(in: CGRect(x: c.x - hub, y: c.y - hub, width: hub * 2, height: hub * 2))

    let img = ctx.makeImage()!
    let url = URL(fileURLWithPath: path) as CFURL
    let dest = CGImageDestinationCreateWithURL(url, UTType.png.identifier as CFString, 1, nil)!
    CGImageDestinationAddImage(dest, img, nil)
    precondition(CGImageDestinationFinalize(dest), "failed to write \(path)")
    print("wrote \(path) (\(px)x\(px))")
}

render(scale: 1, to: "\(outDir)/tray.png")
render(scale: 2, to: "\(outDir)/tray@2x.png")
