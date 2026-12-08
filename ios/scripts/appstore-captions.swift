// An App Store screenshot from a capture: a caption over the screen, on Trek's Night navy.
//   appstore-captions <capture.png> <out.png> <width> <height> <headline> <line> <dot: 0|1>
// Spectral for the headline and Inter for the line (the app's own fonts, ios/Trek/Resources/Fonts);
// ember only as the dot before a headline whose screen waits on the reader ("needs you").
// The output is opaque sRGB, as App Store Connect wants. appstore-screenshots.sh compiles and runs it.
import AppKit
import ImageIO
import CoreText
let a = CommandLine.arguments
let (inp, outp, W, H, head, sub, dot) = (a[1], a[2], CGFloat(Double(a[3])!), CGFloat(Double(a[4])!), a[5], a[6], a[7] == "1")
let fonts = ProcessInfo.processInfo.environment["TREK_FONTS"] ?? URL(fileURLWithPath: #filePath).deletingLastPathComponent().appendingPathComponent("../Trek/Resources/Fonts/").standardized.path + "/"
for f in ["Spectral-SemiBold.ttf", "Inter-Regular.ttf", "Inter-Medium.ttf"] {
    CTFontManagerRegisterFontsForURL(URL(fileURLWithPath: fonts + f) as CFURL, .process, nil)
}
func hex(_ h: UInt32) -> NSColor { NSColor(srgbRed: CGFloat((h >> 16) & 255) / 255, green: CGFloat((h >> 8) & 255) / 255, blue: CGFloat(h & 255) / 255, alpha: 1) }
let pad = W > 1500  // iPad
let ctx = CGContext(data: nil, width: Int(W), height: Int(H), bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)!
NSGraphicsContext.saveGraphicsState()
NSGraphicsContext.current = NSGraphicsContext(cgContext: ctx, flipped: false)
// Ground: Night navy, a little lighter at the top.
let grad = NSGradient(colors: [hex(0x172033), hex(0x0E1522), hex(0x0A101C)], atLocations: [0, 0.45, 1], colorSpace: .sRGB)!
grad.draw(in: NSRect(x: 0, y: 0, width: W, height: H), angle: -90)
// Text block (AppKit y goes up).
let side: CGFloat = pad ? 170 : 110
let headSize: CGFloat = pad ? 128 : 104
let subSize: CGFloat = pad ? 54 : 50
let para = NSMutableParagraphStyle(); para.alignment = .center; para.lineHeightMultiple = 0.95
let headAttr: [NSAttributedString.Key: Any] = [.font: NSFont(name: "Spectral-SemiBold", size: headSize)!, .foregroundColor: hex(0xE3E8F2), .paragraphStyle: para, .kern: -1.5]
let para2 = NSMutableParagraphStyle(); para2.alignment = .center; para2.lineHeightMultiple = 1.15
let subAttr: [NSAttributedString.Key: Any] = [.font: NSFont(name: "Inter-Regular", size: subSize)!, .foregroundColor: hex(0x9AA6BD), .paragraphStyle: para2]
let textW = W - side * 2
// The screen starts at the same height on every image, the caption above it.
let screenTop: CGFloat = pad ? 470 : 600
let hs = NSAttributedString(string: head, attributes: headAttr)
let hb = hs.boundingRect(with: NSSize(width: textW, height: 1000), options: [.usesLineFragmentOrigin])
let ss = NSAttributedString(string: sub, attributes: subAttr)
let sb = ss.boundingRect(with: NSSize(width: textW, height: 1000), options: [.usesLineFragmentOrigin])
let gapText: CGFloat = pad ? 36 : 34
// Room for a two-line subline on every image, so the headline sits at one height across the set.
let twoLines = NSAttributedString(string: "A\nB", attributes: subAttr).boundingRect(with: NSSize(width: textW, height: 1000), options: [.usesLineFragmentOrigin]).height
let block = hb.height + gapText + max(sb.height, twoLines)
let band = screenTop - (pad ? 60 : 90)
let topY = (pad ? 30 : 60) + (band - block) / 2
var y = H - topY - hb.height
hs.draw(with: NSRect(x: side, y: y, width: textW, height: hb.height), options: [.usesLineFragmentOrigin])
if dot {
    // Ember means "needs you": one dot before a headline whose screen waits on the reader.
    let line = NSAttributedString(string: head.components(separatedBy: "\n")[0], attributes: headAttr)
    let lw = line.boundingRect(with: NSSize(width: textW, height: 1000), options: [.usesLineFragmentOrigin]).width
    let d: CGFloat = headSize * 0.22
    let cx = W / 2 - lw / 2 - d * 1.9
    let cy = H - topY - headSize * 0.62
    hex(0xFF7A3D).setFill(); NSBezierPath(ovalIn: NSRect(x: cx - d / 2, y: cy - d / 2, width: d, height: d)).fill()
}
y -= gapText + sb.height
ss.draw(with: NSRect(x: side, y: y, width: textW, height: sb.height), options: [.usesLineFragmentOrigin])
// The screen, scaled, its top corners rounded, running off the bottom edge.
let shot = NSImage(contentsOfFile: inp)!
let srep = shot.representations[0]
let sw = CGFloat(srep.pixelsWide), sh = CGFloat(srep.pixelsHigh)
// The whole screen shows, its foot clear of the edge.
let dh = H - screenTop - (pad ? 70 : 80)
let dw = sw * dh / sh
let top = H - screenTop
let rect = NSRect(x: (W - dw) / 2, y: top - dh, width: dw, height: dh)
let r: CGFloat = pad ? 56 : 128 * dw / sw  // the screen's own corner, scaled
let clip = NSBezierPath(roundedRect: rect, xRadius: r, yRadius: r)
ctx.saveGState()
let shadow = NSShadow(); shadow.shadowColor = NSColor.black.withAlphaComponent(0.55); shadow.shadowBlurRadius = 80; shadow.shadowOffset = NSSize(width: 0, height: -20); shadow.set()
hex(0x0A101C).setFill(); clip.fill()
ctx.restoreGState()
ctx.saveGState(); clip.addClip()
shot.draw(in: rect, from: .zero, operation: .sourceOver, fraction: 1)
ctx.restoreGState()
hex(0x33456A).setStroke(); clip.lineWidth = pad ? 4 : 5; clip.stroke()
NSGraphicsContext.restoreGraphicsState()
// Opaque, sRGB, no alpha: what App Store Connect wants.
let img = ctx.makeImage()!
let dest = CGImageDestinationCreateWithURL(URL(fileURLWithPath: outp) as CFURL, "public.png" as CFString, 1, nil)!
CGImageDestinationAddImage(dest, img, nil); CGImageDestinationFinalize(dest)
print(outp)
