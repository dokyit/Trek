// Bench Form: the stand-in app `computer-bench` fills in. A window with three text fields, a
// checkbox, a pop-up and a Submit button, made of plain AppKit controls, so it reads and acts as
// any Mac form does. It holds nothing of anyone's: what it's given goes to form-state.json beside
// its bundle (rewritten on every change, with "submitted" once Submit is pressed), which is how
// the benchmark checks a run without looking at the screen. With a file named `scene` beside the
// bundle it shows one of the harder windows of scenes.swift instead.
//
// Built by `computer-bench` with swiftc into a bundle of its own (LSUIElement: no Dock tile).

import AppKit

let beside = Bundle.main.bundleURL.deletingLastPathComponent()

func save(_ state: [String: Any]) {
    if let data = try? JSONSerialization.data(withJSONObject: state, options: [.sortedKeys]) {
        try? data.write(to: beside.appendingPathComponent("form-state.json"), options: .atomic)
    }
}

final class Form: NSObject, NSApplicationDelegate, NSTextFieldDelegate, NSWindowDelegate {
    let window = NSWindow(
        contentRect: NSRect(x: 0, y: 0, width: 420, height: 300),
        styleMask: [.titled, .closable, .miniaturizable],
        backing: .buffered, defer: false)
    let name = NSTextField()
    let email = NSTextField()
    let city = NSTextField()
    let plan = NSPopUpButton()
    let updates = NSButton(checkboxWithTitle: "Send me updates", target: nil, action: nil)
    let status = NSTextField(labelWithString: "Not submitted")
    var submitted = false

    func row(_ label: String, _ control: NSView, _ y: CGFloat) {
        let text = NSTextField(labelWithString: label)
        text.frame = NSRect(x: 20, y: y, width: 90, height: 22)
        text.alignment = .right
        control.frame = NSRect(x: 120, y: y, width: 270, height: 24)
        window.contentView?.addSubview(text)
        window.contentView?.addSubview(control)
        if let field = control as? NSTextField {
            field.setAccessibilityLabel(label)
            field.delegate = self
        } else {
            control.setAccessibilityLabel(label)
        }
    }

    func applicationDidFinishLaunching(_ note: Notification) {
        window.title = "Bench Form"
        window.delegate = self
        row("Name", name, 240)
        row("Email", email, 200)
        row("City", city, 160)
        plan.addItems(withTitles: ["Free", "Team", "Enterprise"])
        plan.target = self
        plan.action = #selector(changed)
        row("Plan", plan, 120)
        updates.frame = NSRect(x: 120, y: 84, width: 270, height: 22)
        updates.target = self
        updates.action = #selector(changed)
        window.contentView?.addSubview(updates)
        let submit = NSButton(title: "Submit", target: self, action: #selector(send))
        submit.frame = NSRect(x: 300, y: 30, width: 90, height: 32)
        window.contentView?.addSubview(submit)
        status.frame = NSRect(x: 20, y: 36, width: 270, height: 20)
        window.contentView?.addSubview(status)
        window.center()
        // Shown without taking the front: the benchmark's agent works in it behind the user's
        // windows, and nothing here asks to be the active app.
        window.orderFront(nil)
        write()
    }

    func controlTextDidChange(_ note: Notification) { edited() }
    @objc func changed() { edited() }

    /// A form changed after it was sent isn't the one that was sent.
    func edited() {
        submitted = false
        status.stringValue = "Not submitted"
        write()
    }

    @objc func send() {
        submitted = true
        status.stringValue = "Submitted"
        write()
    }

    func write() {
        let state: [String: Any] = [
            "name": name.stringValue,
            "email": email.stringValue,
            "city": city.stringValue,
            "plan": plan.titleOfSelectedItem ?? "",
            "updates": updates.state == .on,
            "submitted": submitted,
        ]
        save(state)
    }

    func windowWillClose(_ note: Notification) { NSApp.terminate(nil) }
}

let app = NSApplication.shared
let kind = try? String(contentsOf: beside.appendingPathComponent("scene"), encoding: .utf8)
    .trimmingCharacters(in: .whitespacesAndNewlines)
let shown: NSApplicationDelegate = kind.map { Scene($0) } ?? Form()
app.delegate = shown
app.setActivationPolicy(.accessory)
app.run()
