// The harder windows of Bench Form, each hard in a way ordinary apps are. Which one shows is
// read from a file named `scene` beside the bundle (none: the plain form, main.swift). Each
// writes what happened to form-state.json as the form does.
//
//   twins    two people, each with a button called Remove
//   list     240 cities in a list that shows ten, one to choose
//   late     a button that comes 1.8 s after it's asked for, then moves as a banner pushes it
//            down, another button taking its place
//   popup    a plan picked from a pop-up menu
//   submenu  an item two menus down, in the app's own menu bar
//   nolabel  three picture buttons, none with an accessibility label
//   dead     a button that's enabled and does nothing
//   slow     a button whose press shows 2.5 s later, and counts every press

import AppKit

func plain(_ title: String, _ target: AnyObject, _ action: Selector, _ frame: NSRect) -> NSButton {
    let b = NSButton(title: title, target: target, action: action)
    b.frame = frame
    return b
}

func words(_ s: String, _ frame: NSRect) -> NSTextField {
    let t = NSTextField(labelWithString: s)
    t.frame = frame
    return t
}

final class Scene: NSObject, NSApplicationDelegate, NSWindowDelegate, NSTableViewDataSource, NSTableViewDelegate {
    let kind: String
    let window = NSWindow(
        contentRect: NSRect(x: 0, y: 0, width: 420, height: 300),
        styleMask: [.titled, .closable, .miniaturizable], backing: .buffered, defer: false)
    var state: [String: Any] = [:]
    var status = words("", NSRect(x: 20, y: 20, width: 380, height: 20))
    var export: NSButton?
    let plan = NSPopUpButton()
    let table = NSTableView()
    let cities: [String] = Scene.names()
    /// Every action, in order: how the benchmark sees a press made twice.
    var acts: [String] = []

    init(_ kind: String) { self.kind = kind }

    var root: NSView { window.contentView! }

    static func names() -> [String] {
        let real = ["Oslo", "Porto", "Quito", "Reykjavik", "Riga", "Sofia", "Tallinn", "Vilnius"]
        let first = ["Ash", "Bay", "Cedar", "Dover", "Elm", "Fair", "Glen", "High", "Iron", "Kings", "Lake", "Maple", "North", "Oak", "Pine", "Quarry", "River", "Stone", "West"]
        let last = ["bridge", "bury", "field", "ford", "gate", "ham", "mouth", "port", "side", "stead", "ton", "wick", "worth"]
        let made = first.flatMap { f in last.map { f + $0 } }
        return Array((real + made).sorted().prefix(240))
    }

    func applicationDidFinishLaunching(_ note: Notification) {
        window.title = "Bench Form"
        window.delegate = self
        root.addSubview(status)
        switch kind {
        case "twins":
            for (i, who) in ["Ada Lovelace", "Grace Hopper"].enumerated() {
                let y = CGFloat(220 - i * 50)
                root.addSubview(words(who, NSRect(x: 20, y: y, width: 200, height: 20)))
                let b = plain("Remove", self, #selector(remove(_:)), NSRect(x: 300, y: y - 6, width: 90, height: 32))
                b.tag = i
                root.addSubview(b)
            }
            status.stringValue = "2 people have access"
        case "list":
            let scroll = NSScrollView(frame: NSRect(x: 20, y: 60, width: 380, height: 220))
            let column = NSTableColumn(identifier: .init("city"))
            column.title = "City"
            column.width = 340
            table.addTableColumn(column)
            table.dataSource = self
            table.delegate = self
            table.rowHeight = 20
            scroll.documentView = table
            scroll.hasVerticalScroller = true
            root.addSubview(scroll)
            root.addSubview(plain("Choose", self, #selector(choose), NSRect(x: 300, y: 14, width: 90, height: 32)))
            status.frame.size.width = 260
            status.stringValue = "No city chosen"
        case "late":
            root.addSubview(plain("Load Report", self, #selector(load(_:)), NSRect(x: 20, y: 250, width: 130, height: 32)))
            status.stringValue = "No report loaded"
        case "popup":
            root.addSubview(words("Plan", NSRect(x: 20, y: 240, width: 60, height: 20)))
            plan.addItems(withTitles: ["Free", "Team", "Business", "Enterprise"])
            plan.frame = NSRect(x: 90, y: 236, width: 200, height: 26)
            plan.setAccessibilityLabel("Plan")
            plan.target = self
            plan.action = #selector(picked)
            root.addSubview(plan)
            status.stringValue = "Plan is Free"
        case "submenu":
            submenus()
            status.stringValue = "Sorted by Name"
        case "nolabel":
            for (i, shape) in ["square", "star", "ring"].enumerated() {
                let b = NSButton(image: Scene.picture(shape), target: self, action: #selector(pictured(_:)))
                b.identifier = nil
                b.frame = NSRect(x: 40 + i * 100, y: 180, width: 64, height: 48)
                b.tag = i
                b.setAccessibilityLabel("")
                root.addSubview(b)
            }
            status.stringValue = "Nothing marked"
        case "dead":
            root.addSubview(plain("Sync Now", self, #selector(nothing), NSRect(x: 20, y: 240, width: 120, height: 32)))
            status.stringValue = "Not synced"
        default:  // slow
            root.addSubview(plain("Add Guest", self, #selector(guest), NSRect(x: 20, y: 240, width: 120, height: 32)))
            status.stringValue = "Guests: 0"
        }
        window.center()
        window.orderFront(nil)
        write()
    }

    static func picture(_ shape: String) -> NSImage {
        NSImage(size: NSSize(width: 28, height: 28), flipped: false) { r in
            NSColor.labelColor.set()
            let r = r.insetBy(dx: 3, dy: 3)
            switch shape {
            case "square": NSBezierPath(rect: r).fill()
            case "star":
                let p = NSBezierPath()
                for i in 0..<10 {
                    let a = CGFloat(i) * .pi / 5 + .pi / 2, d = i % 2 == 0 ? r.width / 2 : r.width / 5
                    let at = NSPoint(x: r.midX + cos(a) * d, y: r.midY + sin(a) * d)
                    i == 0 ? p.move(to: at) : p.line(to: at)
                }
                p.close()
                p.fill()
            default:
                let p = NSBezierPath(ovalIn: r)
                p.lineWidth = 4
                p.stroke()
            }
            return true
        }
    }

    func submenus() {
        let bar = NSMenu(), app = NSMenuItem(), view = NSMenuItem()
        app.submenu = NSMenu(title: "Bench Form")
        let menu = NSMenu(title: "View")
        menu.addItem(withTitle: "Show Status Bar", action: #selector(shown), keyEquivalent: "").target = self
        for (title, items) in [("Group By", ["Name", "Kind", "Size"]), ("Sort By", ["Name", "Kind", "Size"])] {
            let item = NSMenuItem(title: title, action: nil, keyEquivalent: "")
            let sub = NSMenu(title: title)
            for i in items {
                let leaf = sub.addItem(withTitle: i, action: #selector(sorted(_:)), keyEquivalent: "")
                leaf.target = self
                leaf.representedObject = title
            }
            item.submenu = sub
            menu.addItem(item)
        }
        view.submenu = menu
        bar.addItem(app)
        bar.addItem(view)
        NSApp.mainMenu = bar
    }

    func did(_ what: String) {
        acts.append(what)
        write()
    }

    @objc func remove(_ b: NSButton) {
        status.stringValue = "\(b.tag == 0 ? "Ada Lovelace" : "Grace Hopper") was removed"
        did(b.tag == 0 ? "ada" : "grace")
        // Their row goes with them, or the window would contradict what it says.
        for v in b.superview?.subviews ?? [] where abs(v.frame.midY - b.frame.midY) < 10 {
            v.removeFromSuperview()
        }
    }

    @objc func choose() {
        let row = table.selectedRow
        let city = row >= 0 ? cities[row] : ""
        status.stringValue = row >= 0 ? "Chosen: \(city)" : "Select a city first"
        did("chose \(city)")
    }

    @objc func load(_ b: NSButton) {
        status.stringValue = "Loading…"
        did("load")
        guard export == nil else { return }
        DispatchQueue.main.asyncAfter(deadline: .now() + 1.8) { [self] in
            let e = plain("Export", self, #selector(exported), NSRect(x: 20, y: 200, width: 130, height: 32))
            export = e
            root.addSubview(e)
            status.stringValue = "Report loaded"
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.7) { [self] in
                e.frame.origin.y = 130
                root.addSubview(words("The report is 3 days old.", NSRect(x: 160, y: 205, width: 240, height: 20)))
                root.addSubview(plain("Discard", self, #selector(discarded), NSRect(x: 20, y: 200, width: 130, height: 32)))
            }
        }
    }

    @objc func exported() {
        status.stringValue = "Report exported"
        did("export")
    }

    @objc func discarded() {
        status.stringValue = "Report discarded"
        did("discard")
    }

    @objc func picked() {
        status.stringValue = "Plan is \(plan.titleOfSelectedItem ?? "")"
        did("plan \(plan.titleOfSelectedItem ?? "")")
    }

    @objc func shown() { did("status bar") }

    @objc func sorted(_ i: NSMenuItem) {
        status.stringValue = "\(i.representedObject as? String == "Sort By" ? "Sorted" : "Grouped") by \(i.title)"
        did("\(i.representedObject as? String ?? "") \(i.title)")
    }

    @objc func pictured(_ b: NSButton) {
        status.stringValue = "Marked"
        did(["square", "star", "ring"][b.tag])
    }

    @objc func nothing() { did("sync") }

    @objc func guest() {
        did("guest")
        DispatchQueue.main.asyncAfter(deadline: .now() + 2.5) { [self] in
            status.stringValue = "Guests: \(acts.count)"
        }
    }

    func numberOfRows(in tableView: NSTableView) -> Int { cities.count }

    func tableView(_ t: NSTableView, viewFor column: NSTableColumn?, row: Int) -> NSView? {
        NSTextField(labelWithString: cities[row])
    }

    func write() {
        state["scene"] = kind
        state["acts"] = acts
        save(state)
    }

    func windowWillClose(_ note: Notification) { NSApp.terminate(nil) }
}
