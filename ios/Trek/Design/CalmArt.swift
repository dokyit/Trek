import SwiftUI
import UIKit

// The art behind words. A flat veil strong enough for the art's brightest pixel turned the whole
// piece to grey; so each piece is made calm once, for the look it's under: its own pixels are
// kept, none merged or softened (a softened painting "could be any photo"), and their brightness
// is pressed into what the look's text allows (4.5:1 for text, 3:1 for grey text, against every
// pixel), with their hue kept. Over the look's own ground, so the darkest of it is the page. Made
// once per look and kept: nothing is worked out while a list scrolls.

/// A piece made calm for a look.
nonisolated enum CalmArt {
    /// What a calm piece is made from and for.
    nonisolated struct Spec: Hashable, Sendable {
        /// The image set (`ArtPiece.asset`).
        var asset: String
        var dark: Bool
        /// The iPad's whole piece, not the phone's tall cut.
        var pad: Bool
        /// The look's ground, text and grey text, `0xRRGGBB`.
        var ground: UInt32
        var text: UInt32
        var muted: UInt32
        /// How many of the file's pixels make one of the piece's own, which are kept, none merged,
        /// only their colours made calm. 0: a piece with no pixels of its own (Light's glows),
        /// made smaller and as smooth as it is.
        var block: Int
        var tone = Tone()
    }

    /// How the brightness is pressed.
    nonisolated struct Tone: Hashable, Sendable {
        /// Under 1 lifts the middle tones, so more of the piece shows. A dark look's piece is
        /// light on a dark ground: lifted a little, its darks stay dark and its shapes keep their
        /// edges. A light look's is a wash, lifted more (`lightGamma`).
        var gamma = 0.85
        /// How soon the brightest tones level off.
        var shoulder = 1.0
        var lightGamma = 0.7
        var lightShoulder = 1.6
        /// The ratios kept, a little over the rule's 4.5 and 3: what's drawn is rounded.
        var text = 4.7
        var muted = 3.2
    }

    /// How many of a glow's pixels make one of its calm piece's: it has no edge that fine.
    static let shrink = 2.5
    /// How far a glow is smoothed, in its calm piece's pixels: the grain of its file goes.
    private static let glowBlur = 1

    /// The luminance the art may have behind words: no more than this under a dark look's text,
    /// no less under a light look's.
    static func limit(text: UInt32, muted: UInt32, dark: Bool, tone: Tone = Tone()) -> Double {
        let t = Scrim.luminance(Scrim.rgb(text)), m = Scrim.luminance(Scrim.rgb(muted))
        if dark { return min((t + 0.05) / tone.text, (m + 0.05) / tone.muted) - 0.05 }
        return max((t + 0.05) * tone.text, (m + 0.05) * tone.muted) - 0.05
    }

    /// `pixels` (sRGB, `0...1`, three to a pixel, `width` across) made calm for `spec`.
    static func calm(_ pixels: [Float], width: Int, spec: Spec) -> [Float] {
        let height = pixels.count / 3 / max(width, 1), count = width * height
        func luminance(_ c: SIMD3<Float>) -> Float { 0.2126 * c.x + 0.7152 * c.y + 0.0722 * c.z }
        // Linear light from here.
        var lum = [Float](repeating: 0, count: count)
        // A piece whose pixels are kept is a handful of colours many times over (a painting has
        // under ten, in a million pixels on a phone): each colour is worked out once.
        var colours: [SIMD3<Float>] = [], which: [Int32] = []
        // A glow: every pixel its own, after the smoothing.
        var p: [Float] = []
        if spec.block > 0 {
            which = [Int32](repeating: 0, count: count)
            var known: [SIMD3<Float>: Int32] = [:]
            var last = SIMD3<Float>(repeating: -1), index: Int32 = 0
            for i in 0..<count {
                let colour = SIMD3(pixels[3 * i], pixels[3 * i + 1], pixels[3 * i + 2])
                // Mostly the pixel before it again.
                if colour != last {
                    if let seen = known[colour] {
                        index = seen
                    } else {
                        index = Int32(colours.count)
                        known[colour] = index
                        colours.append(SIMD3(linear(colour.x), linear(colour.y), linear(colour.z)))
                    }
                    last = colour
                }
                which[i] = index
                lum[i] = luminance(colours[Int(index)])
            }
        } else {
            p = pixels
            for _ in 0..<3 { p = boxBlur(p, width: width, height: height, radius: glowBlur) }
            for i in p.indices { p[i] = linear(p[i]) }
            for i in 0..<count { lum[i] = luminance(SIMD3(p[3 * i], p[3 * i + 1], p[3 * i + 2])) }
        }
        let ground = Scrim.rgb(spec.ground).map { linear(Float($0)) }
        let g = SIMD3(ground[0], ground[1], ground[2]), lg = luminance(g)
        let limit = Float(Self.limit(text: spec.text, muted: spec.muted, dark: spec.dark, tone: spec.tone))
        let sorted = lum.sorted()
        // The piece's own brightest and darkest, but for a stray pixel.
        let high = sorted[min(count - 1, Int(Double(count) * 0.995))], low = sorted[Int(Double(count) * 0.005)]
        let gamma = Float(spec.dark ? spec.tone.gamma : spec.tone.lightGamma)
        let k = Float(spec.dark ? spec.tone.shoulder : spec.tone.lightShoulder), full = 1 - exp(-k)
        func curve(_ x: Float) -> Float { min(1, (1 - exp(-k * pow(max(x, 0), gamma))) / full) }
        let top = max(limit, lg), bottom = min(limit, lg)
        /// One colour (linear) made calm, as it's drawn (sRGB).
        func calmed(_ c: SIMD3<Float>) -> SIMD3<Float> {
            let l = luminance(c)
            var out: SIMD3<Float>
            if spec.dark {
                // The art as light on the ground: each pixel's colour, as bright as the text lets it be.
                let add = (top - lg) * curve(l / max(high, 1e-4))
                // Nearly black has no colour to keep.
                let sure = min(1, l / 0.004)
                let chroma = SIMD3<Float>(repeating: 1) + (c / max(l, 1e-5) - 1) * sure
                out = g + add * chroma
            } else {
                // The art as a wash on the ground: each pixel's own colour, lifted to as dark as the
                // text lets it be, and less of it the lighter it is, so the piece's paper is the page.
                let span = lg - bottom, f = curve(max(0, high - l) / max(high - low, 1e-4))
                let lift = (lg - span * f) / max(l, 1e-5), keep = min(1, f * 2)
                out = g * (1 - keep) + (c * lift).clamped(lowerBound: .zero, upperBound: .one) * keep
                // A channel that ran out of room left the pixel darker than meant.
                let now = luminance(out)
                if now < bottom, lg > now {
                    let back = (bottom - now) / (lg - now)
                    out = out * (1 - back) + g * back
                }
            }
            out.clamp(lowerBound: .zero, upperBound: .one)
            return SIMD3(encoded(out.x), encoded(out.y), encoded(out.z))
        }
        var out = [Float](repeating: 0, count: count * 3)
        if spec.block > 0 {
            let made = colours.map(calmed)
            for i in 0..<count {
                let c = made[Int(which[i])]
                out[3 * i] = c.x; out[3 * i + 1] = c.y; out[3 * i + 2] = c.z
            }
        } else {
            for i in 0..<count {
                let c = calmed(SIMD3(p[3 * i], p[3 * i + 1], p[3 * i + 2]))
                out[3 * i] = c.x; out[3 * i + 1] = c.y; out[3 * i + 2] = c.z
            }
        }
        return out
    }

    /// The least contrast `text` has against any pixel of `pixels` (sRGB, three to a pixel).
    static func leastContrast(of text: UInt32, over pixels: [Float]) -> Double {
        let t = Scrim.luminance(Scrim.rgb(text))
        var least = Double.infinity
        for i in stride(from: 0, to: pixels.count - 2, by: 3) {
            let l = Scrim.luminance([Double(pixels[i]), Double(pixels[i + 1]), Double(pixels[i + 2])])
            least = min(least, (max(t, l) + 0.05) / (min(t, l) + 0.05))
        }
        return least
    }

    /// `image` drawn `width` by `height`, as sRGB `0...1`, three to a pixel.
    static func pixels(of image: CGImage, width: Int, height: Int, smooth: Bool = true) -> [Float]? {
        var bytes = [UInt8](repeating: 0, count: width * height * 4)
        let drawn = bytes.withUnsafeMutableBytes { raw -> Bool in
            guard let space = CGColorSpace(name: CGColorSpace.sRGB),
                  let context = CGContext(data: raw.baseAddress, width: width, height: height, bitsPerComponent: 8, bytesPerRow: width * 4,
                                          space: space, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue) else { return false }
            // Not smooth: each pixel is one of the image's own, none mixed with its neighbours.
            context.interpolationQuality = smooth ? .high : .none
            context.draw(image, in: CGRect(x: 0, y: 0, width: width, height: height))
            return true
        }
        guard drawn else { return nil }
        var out = [Float](repeating: 0, count: width * height * 3)
        for i in 0..<(width * height) {
            for c in 0..<3 { out[3 * i + c] = Float(bytes[4 * i + c]) / 255 }
        }
        return out
    }

    /// The picture `pixels` make.
    static func image(_ pixels: [Float], width: Int, height: Int) -> CGImage? {
        var bytes = [UInt8](repeating: 255, count: width * height * 4)
        for i in 0..<(width * height) {
            // Rounded towards the ground's side of the limit is not known here; the limit has room.
            for c in 0..<3 { bytes[4 * i + c] = UInt8(min(max(pixels[3 * i + c] * 255, 0), 255).rounded()) }
        }
        guard let space = CGColorSpace(name: CGColorSpace.sRGB), let data = CFDataCreate(nil, bytes, bytes.count),
              let provider = CGDataProvider(data: data) else { return nil }
        return CGImage(width: width, height: height, bitsPerComponent: 8, bitsPerPixel: 32, bytesPerRow: width * 4, space: space,
                       bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.noneSkipLast.rawValue), provider: provider, decode: nil,
                       shouldInterpolate: true, intent: .defaultIntent)
    }

    /// `source` made calm for `spec`.
    static func render(_ source: CGImage, spec: Spec) -> CGImage? {
        // Its own pixels kept: one for each of the art's, where the file is whole blocks of them.
        let whole = spec.block > 1 && source.width % spec.block == 0 && source.height % spec.block == 0
        let step = spec.block > 0 ? (whole ? Double(spec.block) : 1) : shrink
        let width = max(1, Int((Double(source.width) / step).rounded())), height = max(1, Int((Double(source.height) / step).rounded()))
        guard let from = pixels(of: source, width: width, height: height, smooth: spec.block == 0) else { return nil }
        return image(calm(from, width: width, spec: spec), width: width, height: height)
    }

    private static func linear(_ v: Float) -> Float { v <= 0.04045 ? v / 12.92 : pow((v + 0.055) / 1.055, 2.4) }
    private static func encoded(_ v: Float) -> Float { v <= 0.0031308 ? v * 12.92 : 1.055 * pow(v, 1 / 2.4) - 0.055 }

    /// One pass of a box blur, `radius` to each side, edges held.
    private static func boxBlur(_ p: [Float], width: Int, height: Int, radius: Int) -> [Float] {
        var mid = [Float](repeating: 0, count: p.count), out = [Float](repeating: 0, count: p.count)
        let span = Float(2 * radius + 1)
        for y in 0..<height {
            for c in 0..<3 {
                var sum: Float = 0
                for x in -radius...radius { sum += p[3 * (y * width + min(max(x, 0), width - 1)) + c] }
                for x in 0..<width {
                    mid[3 * (y * width + x) + c] = sum / span
                    sum += p[3 * (y * width + min(x + radius + 1, width - 1)) + c] - p[3 * (y * width + max(x - radius, 0)) + c]
                }
            }
        }
        for x in 0..<width {
            for c in 0..<3 {
                var sum: Float = 0
                for y in -radius...radius { sum += mid[3 * (min(max(y, 0), height - 1) * width + x) + c] }
                for y in 0..<height {
                    out[3 * (y * width + x) + c] = sum / span
                    sum += mid[3 * (min(y + radius + 1, height - 1) * width + x) + c] - mid[3 * (max(y - radius, 0) * width + x) + c]
                }
            }
        }
        return out
    }
}

/// The calm pieces made so far. A piece is made off the main thread the first time a look asks
/// for it, and whoever drew without it draws again when it's there.
@MainActor @Observable
final class CalmArtStore {
    static let shared = CalmArtStore()

    private var made: [CalmArt.Spec: UIImage] = [:]
    @ObservationIgnored private var making: Set<CalmArt.Spec> = []
    /// The last few looks': a theme tried and left needn't be made again.
    @ObservationIgnored private var order: [CalmArt.Spec] = []
    private static let kept = 6

    /// The calm piece for `spec`, once it's made.
    func image(_ spec: CalmArt.Spec) -> UIImage? {
        if let image = made[spec] {
            // The one on screen is the last to go, however many were tried since it was made.
            if order.last != spec, let i = order.firstIndex(of: spec) { order.append(order.remove(at: i)) }
            return image
        }
        if making.insert(spec).inserted { make(spec) }
        return nil
    }

    private func make(_ spec: CalmArt.Spec) {
        let traits = UITraitCollection { t in
            t.userInterfaceStyle = spec.dark ? .dark : .light
            t.userInterfaceIdiom = spec.pad ? .pad : .phone
        }
        guard let source = UIImage(named: spec.asset, in: nil, compatibleWith: traits)?.cgImage else { return }
        Task.detached(priority: .userInitiated) {
            let start = CACurrentMediaTime()
            let calm = CalmArt.render(source, spec: spec).map { UIImage(cgImage: $0) }
            let took = CACurrentMediaTime() - start
            await MainActor.run {
                // Once for a piece and a look: a line here while a list scrolls would be a fault.
                Perf.report("calm art made: \(spec.asset) \(spec.dark ? "dark" : "light") in \(Perf.ms(took))")
                self.making.remove(spec)
                guard let calm else { return }
                self.made[spec] = calm
                self.order.append(spec)
                while self.order.count > Self.kept { self.made[self.order.removeFirst()] = nil }
            }
        }
    }
}
