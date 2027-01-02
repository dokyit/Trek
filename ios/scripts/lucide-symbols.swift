// Make SF Symbols-style custom symbols (`.symbolset`, template v4.0) from the Lucide icons the Mac
// app draws, so the phone shows the same icon and it sizes, aligns and takes weight like an SF
// Symbol beside it. Each Lucide stroke is outlined with CoreGraphics at the stroke width SF
// Symbols uses for that weight and scale (measured from `minus` at 100 pt), on Lucide's 24-unit
// grid scaled so its 18-unit square is SF's `square` (centreline 63/81/105 units at S/M/L),
// centred on the symbols' axis. All 27 weight × scale variants are written, so nothing is
// interpolated.
//
//   swift ios/scripts/lucide-symbols.swift [icons folder]
//
// Makes each `lucide-…` and `trek-…` that `TrekSymbol` (Theme.swift) names, which says what each is
// for, as the Mac's `Mark` (trek-app's icons.rs) does.
// The folder defaults to the `gpui-kit-assets` crate the Mac app is built with (Cargo.toml), in
// Cargo's registry; Trek's own drawings come from crates/trek-assets. Writes
// ios/Trek/Assets.xcassets/Lucide/lucide-<name>.symbolset (trek-<name> for Trek's own).
import CoreGraphics
import Foundation

let weights = ["Ultralight", "Thin", "Light", "Regular", "Medium", "Semibold", "Bold", "Heavy", "Black"]
/// SF Symbols' stroke at 100 pt for each weight, per scale (the thickness of `minus`).
let strokes: [String: [CGFloat]] = [
    "S": [2.0, 3.4, 5.6, 7.8, 9.4, 11.0, 13.0, 15.0, 17.0],
    "M": [2.2, 3.6, 5.8, 8.0, 9.8, 11.8, 14.0, 17.0, 20.0],
    "L": [2.8, 5.0, 8.0, 10.8, 13.0, 15.4, 18.0, 21.6, 25.0],
]
/// Template units per Lucide unit, and the height of the symbols' axis above the baseline.
let unit: [String: CGFloat] = ["S": 3.5, "M": 4.5, "L": 105.0 / 18]
let axis: [String: CGFloat] = ["S": 35.5, "M": 36.3, "L": 36.0]
let baseline: [String: CGFloat] = ["S": 696, "M": 1126, "L": 1556]
let capline: [String: CGFloat] = ["S": 625.541, "M": 1055.54, "L": 1485.54]
let column = { (i: Int) -> CGFloat in 559.711 + CGFloat(i) * 296.711 }

// MARK: Reading Lucide's SVG

func attrs(_ tag: String) -> [String: String] {
    var out: [String: String] = [:]
    let re = try! NSRegularExpression(pattern: #"([a-zA-Z0-9-]+)="([^"]*)""#)
    for m in re.matches(in: tag, range: NSRange(tag.startIndex..., in: tag)) {
        out[String(tag[Range(m.range(at: 1), in: tag)!])] = String(tag[Range(m.range(at: 2), in: tag)!])
    }
    return out
}

/// An SVG path's `d`, as a CGPath: every command, arcs as cubics.
func parse(_ d: String) -> CGMutablePath {
    var tokens: [String] = []
    let re = try! NSRegularExpression(pattern: #"[A-Za-z]|-?(?:\d+\.?\d*|\.\d+)(?:e-?\d+)?"#)
    for m in re.matches(in: d, range: NSRange(d.startIndex..., in: d)) { tokens.append(String(d[Range(m.range, in: d)!])) }
    let path = CGMutablePath()
    var i = 0, cmd = "M"
    var cur = CGPoint.zero, start = CGPoint.zero, lastCtrl: CGPoint? = nil, lastQuad: CGPoint? = nil
    func num() -> CGFloat { defer { i += 1 }; return CGFloat(Double(tokens[i])!) }
    /// An arc's flag: one digit, which may run into the number after it ("a2 2 0 012-2").
    func flag() -> Bool {
        let on = tokens[i].first == "1"
        if tokens[i].count > 1 { tokens[i].removeFirst() } else { i += 1 }
        return on
    }
    while i < tokens.count {
        if tokens[i].first!.isLetter { cmd = tokens[i]; i += 1 }
        let rel = cmd == cmd.lowercased() && cmd.lowercased() != "z"
        let o = rel ? cur : .zero
        var ctrl: CGPoint? = nil, quad: CGPoint? = nil
        switch cmd.lowercased() {
        case "m":
            cur = CGPoint(x: o.x + num(), y: o.y + num()); start = cur; path.move(to: cur)
            cmd = rel ? "l" : "L"
        case "l": cur = CGPoint(x: o.x + num(), y: o.y + num()); path.addLine(to: cur)
        case "h": cur.x = (rel ? cur.x : 0) + num(); path.addLine(to: cur)
        case "v": cur.y = (rel ? cur.y : 0) + num(); path.addLine(to: cur)
        case "c":
            let c1 = CGPoint(x: o.x + num(), y: o.y + num()), c2 = CGPoint(x: o.x + num(), y: o.y + num())
            cur = CGPoint(x: o.x + num(), y: o.y + num()); path.addCurve(to: cur, control1: c1, control2: c2); ctrl = c2
        case "s":
            let c1 = lastCtrl.map { CGPoint(x: 2 * cur.x - $0.x, y: 2 * cur.y - $0.y) } ?? cur
            let c2 = CGPoint(x: o.x + num(), y: o.y + num())
            cur = CGPoint(x: o.x + num(), y: o.y + num()); path.addCurve(to: cur, control1: c1, control2: c2); ctrl = c2
        case "q":
            let c = CGPoint(x: o.x + num(), y: o.y + num())
            cur = CGPoint(x: o.x + num(), y: o.y + num()); path.addQuadCurve(to: cur, control: c); quad = c
        case "t":
            let c = lastQuad.map { CGPoint(x: 2 * cur.x - $0.x, y: 2 * cur.y - $0.y) } ?? cur
            cur = CGPoint(x: o.x + num(), y: o.y + num()); path.addQuadCurve(to: cur, control: c); quad = c
        case "a":
            let rx = num(), ry = num(), rot = num(), large = flag(), sweep = flag()
            let end = CGPoint(x: o.x + num(), y: o.y + num())
            arc(path, from: cur, to: end, rx: rx, ry: ry, rotation: rot, large: large, sweep: sweep); cur = end
        case "z": path.closeSubpath(); cur = start
        default: fatalError("unknown path command \(cmd)")
        }
        lastCtrl = ctrl; lastQuad = quad
    }
    return path
}

/// SVG's endpoint arc (F.6.5 of the SVG spec), as cubics of at most a quarter turn each.
func arc(_ path: CGMutablePath, from p0: CGPoint, to p1: CGPoint, rx: CGFloat, ry: CGFloat, rotation: CGFloat, large: Bool, sweep: Bool) {
    var rx = abs(rx), ry = abs(ry)
    guard rx > 0, ry > 0, p0 != p1 else { path.addLine(to: p1); return }
    let phi = rotation * .pi / 180, cosP = cos(phi), sinP = sin(phi)
    let dx = (p0.x - p1.x) / 2, dy = (p0.y - p1.y) / 2
    let x1 = cosP * dx + sinP * dy, y1 = -sinP * dx + cosP * dy
    let lambda = (x1 * x1) / (rx * rx) + (y1 * y1) / (ry * ry)
    if lambda > 1 { rx *= sqrt(lambda); ry *= sqrt(lambda) }
    let num = rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1
    let den = rx * rx * y1 * y1 + ry * ry * x1 * x1
    var co = sqrt(max(0, num / den)); if large == sweep { co = -co }
    let cx1 = co * rx * y1 / ry, cy1 = -co * ry * x1 / rx
    let cx = cosP * cx1 - sinP * cy1 + (p0.x + p1.x) / 2, cy = sinP * cx1 + cosP * cy1 + (p0.y + p1.y) / 2
    func angle(_ ux: CGFloat, _ uy: CGFloat, _ vx: CGFloat, _ vy: CGFloat) -> CGFloat {
        let a = atan2(ux * vy - uy * vx, ux * vx + uy * vy); return a
    }
    let theta1 = angle(1, 0, (x1 - cx1) / rx, (y1 - cy1) / ry)
    var delta = angle((x1 - cx1) / rx, (y1 - cy1) / ry, (-x1 - cx1) / rx, (-y1 - cy1) / ry)
    if !sweep && delta > 0 { delta -= 2 * .pi } else if sweep && delta < 0 { delta += 2 * .pi }
    let n = max(1, Int(ceil(abs(delta) / (.pi / 2) - 1e-9)))
    let step = delta / CGFloat(n), k = 4 / 3 * tan(step / 4)
    func point(_ t: CGFloat) -> CGPoint {
        CGPoint(x: cx + rx * cos(t) * cosP - ry * sin(t) * sinP, y: cy + rx * cos(t) * sinP + ry * sin(t) * cosP)
    }
    func deriv(_ t: CGFloat) -> CGPoint {
        CGPoint(x: -rx * sin(t) * cosP - ry * cos(t) * sinP, y: -rx * sin(t) * sinP + ry * cos(t) * cosP)
    }
    var t = theta1
    for s in 0..<n {
        let t2 = t + step, a = point(t), b = s == n - 1 ? p1 : point(t2), da = deriv(t), db = deriv(t2)
        path.addCurve(to: b, control1: CGPoint(x: a.x + k * da.x, y: a.y + k * da.y),
                      control2: CGPoint(x: b.x - k * db.x, y: b.y - k * db.y))
        t = t2
    }
}

func num(_ a: [String: String], _ k: String, _ d: CGFloat = 0) -> CGFloat { a[k].flatMap { Double($0) }.map { CGFloat($0) } ?? d }

/// The icon's own shapes, one after another: kept in the file made from it, so the check that the
/// phones draw what the Mac draws (crates/trek-assets/tests/phone_symbols.rs) can tell when the
/// Mac's drawing has changed since.
func source(_ svg: String) -> String {
    let re = try! NSRegularExpression(pattern: #"<(path|rect|circle|ellipse|line|polyline|polygon)\b[^>]*>"#)
    return re.matches(in: svg, range: NSRange(svg.startIndex..., in: svg))
        .map { svg[Range($0.range, in: svg)!].split(whereSeparator: \.isWhitespace).joined(separator: " ") }
        .joined()
}

/// The icon's strokes, in Lucide's 24-unit grid.
func shapes(_ svg: String) -> [CGPath] {
    var out: [CGPath] = []
    let re = try! NSRegularExpression(pattern: #"<(path|rect|circle|ellipse|line|polyline|polygon)\b[^>]*>"#)
    for m in re.matches(in: svg, range: NSRange(svg.startIndex..., in: svg)) {
        let tag = String(svg[Range(m.range, in: svg)!]), kind = String(svg[Range(m.range(at: 1), in: svg)!]), a = attrs(tag)
        switch kind {
        case "path": out.append(parse(a["d"]!))
        case "rect":
            let r = CGRect(x: num(a, "x"), y: num(a, "y"), width: num(a, "width"), height: num(a, "height"))
            let rx = num(a, "rx", num(a, "ry")), ry = num(a, "ry", rx)
            out.append(CGPath(roundedRect: r, cornerWidth: min(rx, r.width / 2), cornerHeight: min(ry, r.height / 2), transform: nil))
        case "circle":
            let r = num(a, "r")
            out.append(CGPath(ellipseIn: CGRect(x: num(a, "cx") - r, y: num(a, "cy") - r, width: 2 * r, height: 2 * r), transform: nil))
        case "ellipse":
            let rx = num(a, "rx"), ry = num(a, "ry")
            out.append(CGPath(ellipseIn: CGRect(x: num(a, "cx") - rx, y: num(a, "cy") - ry, width: 2 * rx, height: 2 * ry), transform: nil))
        case "line": out.append(parse("M\(num(a, "x1")) \(num(a, "y1"))L\(num(a, "x2")) \(num(a, "y2"))"))
        default: out.append(parse("M" + a["points"]! + (kind == "polygon" ? "z" : "")))
        }
    }
    return out
}

// MARK: Writing the template

func fmt(_ v: CGFloat) -> String {
    var s = String(format: "%.3f", Double(v))
    while s.hasSuffix("0") { s.removeLast() }
    if s.hasSuffix(".") { s.removeLast() }
    return s == "-0" ? "0" : s
}

func svgData(_ p: CGPath) -> String {
    var d = ""
    p.applyWithBlock { e in
        let pts = e.pointee.points
        func pt(_ i: Int) -> String { "\(fmt(pts[i].x)) \(fmt(pts[i].y))" }
        switch e.pointee.type {
        case .moveToPoint: d += "M\(pt(0))"
        case .addLineToPoint: d += "L\(pt(0))"
        case .addQuadCurveToPoint: d += "Q\(pt(0)) \(pt(1))"
        case .addCurveToPoint: d += "C\(pt(0)) \(pt(1)) \(pt(2))"
        case .closeSubpath: d += "Z"
        @unknown default: break
        }
    }
    return d
}

func template(_ name: String, _ credit: String, _ source: String, _ lucide: [CGPath]) -> String {
    var guides = "", symbols = ""
    for scale in ["S", "M", "L"] {
        let k = unit[scale]!, base = baseline[scale]!
        guides += """
          <line id="Baseline-\(scale)" style="fill:none;stroke:#27AAE1;opacity:1;stroke-width:0.5;" x1="263" x2="3036" y1="\(fmt(base))" y2="\(fmt(base))"/>
          <line id="Capline-\(scale)" style="fill:none;stroke:#27AAE1;opacity:1;stroke-width:0.5;" x1="263" x2="3036" y1="\(fmt(capline[scale]!))" y2="\(fmt(capline[scale]!))"/>

        """
        for (i, weight) in weights.enumerated() {
            let w = strokes[scale]![i]
            // Lucide's grid to the variant's own space: x from its left margin, y up from the baseline.
            var t = CGAffineTransform(translationX: 0, y: -axis[scale]!).scaledBy(x: k, y: k).translatedBy(x: 0, y: -12)
            var outline = CGMutablePath() as CGPath
            for s in lucide {
                let stroked = s.copy(using: &t)!.copy(strokingWithWidth: w, lineCap: .round, lineJoin: .round, miterLimit: 10)
                outline = outline.isEmpty ? stroked.normalized() : outline.union(stroked)
            }
            let advance = 24 * k, left = column(i) - advance / 2, v = "\(weight)-\(scale)"
            let top = fmt(base - 120), bottom = fmt(base + 24)
            guides += """
              <line id="left-margin-\(v)" style="fill:none;stroke:#00AEEF;stroke-width:0.5;opacity:1.0;" x1="\(fmt(left))" x2="\(fmt(left))" y1="\(top)" y2="\(bottom)"/>
              <line id="right-margin-\(v)" style="fill:none;stroke:#00AEEF;stroke-width:0.5;opacity:1.0;" x1="\(fmt(left + advance))" x2="\(fmt(left + advance))" y1="\(top)" y2="\(bottom)"/>

            """
            symbols += """
              <g id="\(v)" transform="matrix(1 0 0 1 \(fmt(left)) \(fmt(base)))">
               <path class="monochrome-0 multicolor-0:tintColor hierarchical-0:primary SFSymbolsPreview000000" d="\(svgData(outline))"/>
              </g>

            """
        }
    }
    return """
    <?xml version="1.0" encoding="UTF-8"?>
    <!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN" "http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd">
    <!-- \(credit), as the Mac app draws it; made by ios/scripts/lucide-symbols.swift. -->
    <!-- From: \(source) -->
    <svg version="1.1" xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="3300" height="2200">
     <style>.monochrome-0 {fill:#000000}
    .multicolor-0:tintColor {fill:#000000}
    .hierarchical-0:primary {fill:#000000}
    .SFSymbolsPreview000000 {fill:#000000;opacity:1.0}
    </style>
     <g id="Notes">
      <rect height="2200" id="artboard" style="fill:white;opacity:1" width="3300" x="0" y="0"/>
      <text id="template-version" style="stroke:none;fill:black;font-family:sans-serif;font-size:13;text-anchor:end;" transform="matrix(1 0 0 1 3036 1933)">Template v.4.0</text>
      <text id="descriptive-name" style="stroke:none;fill:black;font-family:sans-serif;font-size:13;text-anchor:end;" transform="matrix(1 0 0 1 3036 1969)">\(name)</text>
     </g>
     <g id="Guides">
    \(guides) </g>
     <g id="Symbols">
    \(symbols) </g>
    </svg>

    """
}

// MARK: Main

let here = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
let root = here.deletingLastPathComponent().deletingLastPathComponent()
func lucideFolder() -> URL {
    if CommandLine.arguments.count > 1 { return URL(fileURLWithPath: CommandLine.arguments[1]) }
    let cargo = try! String(contentsOf: root.appendingPathComponent("Cargo.toml"), encoding: .utf8)
    let version = cargo.range(of: #"gpui-kit = \{ version = "=([0-9.]+)""#, options: .regularExpression)
        .map { String(cargo[$0]).components(separatedBy: "\"=")[1].dropLast() }!
    let registry = FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent(".cargo/registry/src")
    for index in (try? FileManager.default.contentsOfDirectory(atPath: registry.path)) ?? [] {
        let icons = registry.appendingPathComponent("\(index)/gpui-kit-assets-\(version)/assets/icons")
        if FileManager.default.fileExists(atPath: icons.path) { return icons }
    }
    fatalError("gpui-kit-assets \(version) isn't in Cargo's registry: run `cargo fetch` first, or name the icons folder")
}

let from = lucideFolder()
let out = root.appendingPathComponent("ios/Trek/Assets.xcassets/Lucide")
try FileManager.default.createDirectory(at: out, withIntermediateDirectories: true)
try #"{"info":{"author":"xcode","version":1},"properties":{"provides-namespace":false}}"#
    .write(to: out.appendingPathComponent("Contents.json"), atomically: true, encoding: .utf8)
let drawn = root.appendingPathComponent("crates/trek-assets/assets/icons")
let named = try String(contentsOf: root.appendingPathComponent("ios/Trek/Design/Theme.swift"), encoding: .utf8)
    .components(separatedBy: "enum TrekSymbol {")[1].components(separatedBy: "\n}")[0]
// A line written another way would be left out without a word, and its drawing never made.
for line in named.components(separatedBy: "\n").map({ $0.trimmingCharacters(in: .whitespaces) }) where line.hasPrefix("static let ") {
    guard line.range(of: #"^static let \w+ = ("(lucide|trek)-[a-z0-9-]+"|\w+|\[)$"#, options: .regularExpression) != nil else {
        fatalError("TrekSymbol has a line this can't read: \(line)")
    }
}
let quoted = try NSRegularExpression(pattern: #"static let \w+ = "((?:lucide|trek)-[a-z0-9-]+)""#)
let names = Set(quoted.matches(in: named, range: NSRange(named.startIndex..., in: named)).map { String(named[Range($0.range(at: 1), in: named)!]) })
for name in names.sorted() {
    let own = name.hasPrefix("trek-"), file = String(name.drop { $0 != "-" }.dropFirst())
    let folder = own ? drawn : from, credit = own ? "Trek's own \"\(file)\"" : "Lucide \"\(file)\" (ISC License, lucide.dev)"
    let svg = try String(contentsOf: folder.appendingPathComponent("\(file).svg"), encoding: .utf8)
    let set = out.appendingPathComponent("\(name).symbolset")
    try FileManager.default.createDirectory(at: set, withIntermediateDirectories: true)
    try template(name, credit, source(svg), shapes(svg)).write(to: set.appendingPathComponent("\(name).svg"), atomically: true, encoding: .utf8)
    try """
    {
      "info" : { "author" : "xcode", "version" : 1 },
      "properties" : { "symbol-rendering-intent" : "template" },
      "symbols" : [ { "filename" : "\(name).svg", "idiom" : "universal" } ]
    }

    """.write(to: set.appendingPathComponent("Contents.json"), atomically: true, encoding: .utf8)
    print("\(name).symbolset")
}
