import SwiftUI
import UserNotifications

@main
struct TrekApp: App {
    @State private var model: AppModel
    /// Push registration's answer (CloudPush's details).
    @UIApplicationDelegateAdaptor(TrekAppDelegate.self) private var appDelegate
    @Environment(\.scenePhase) private var phase
    /// Taps on notes from a Mac: the notification center's delegate from launch on.
    private static let taps = NotificationTaps()

    init() {
        TrekFont.styleBars()
        let model = AppModel()
        _model = State(initialValue: model)
        // Before any window too: a spoken or Shortcuts request may be why iOS started the app.
        Voice.app = model
        // Before any window: iOS may start the app in the background just for this.
        TurnActivityAnswers.handler = { [weak model] thread, request, allow in
            await model?.answerFromActivity(thread: thread, request: request, allow: allow)
        }
        UNUserNotificationCenter.current().delegate = Self.taps
        TrekAppDelegate.cloudPush = model.cloudPush
        // Trek Plus: purchases, renewals and refunds are heard from launch on (StoreKit asks it).
        // Not while unit tests run in the app: theirs is a StoreKit test session, which the app's
        // own StoreKit connection, made first, would stand in front of.
        if ProcessInfo.processInfo.environment["XCTestConfigurationFilePath"] == nil { model.plus.start() }
    }

    /// Notes from a Mac through iCloud: asked for once a Mac is paired (it's what sends them).
    private func setUpCloudPush() async {
        await model.cloudPush.start(ask: model.mode == .live && model.links.contains { !$0.isPhone })
    }

    var body: some Scene {
        WindowGroup {
            RootView()
                .environment(model)
                .task {
                    #if DEBUG
                    // A Mac paired at an address that never answers (`-TrekSeedPaired
                    // 10.255.255.1:7420`): proves the banner reaches Try now (docs/never-hangs.md).
                    if let address = Launch.seedPaired {
                        PairedMac.clear()
                        PairedMac.save(PairedMac(address: address, token: "seeded", hostName: "Studio",
                                                 hostId: "seeded-mac", transport: .plain))
                        UserDefaults.standard.set(false, forKey: "demoMode")
                    }
                    #endif
                    #if DEBUG
                    Launch.applyWindow()
                    // Notification taps in the simulator (`-TrekAskNotifications YES`): a debug
                    // build has no iCloud, so nothing else asks, and `simctl push` shows nothing.
                    if UserDefaults.standard.bool(forKey: "TrekAskNotifications") {
                        _ = try? await UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound, .badge])
                    }
                    #endif
                    model.boot(demo: Launch.demo)
                    Self.taps.attach { url in _ = model.openNotification(url) }
                    await setUpCloudPush()
                    // Screenshots: show the confirmation for a link, as if it had been opened.
                    if let s = Launch.link, let link = PairingLink(s) { model.offer(link) }
                    // Screenshots of the paywall: `-TrekSheet plus`, or `plus:newThreads` for what asked.
                    if let sheet = Launch.sheet, sheet == "plus" || sheet.hasPrefix("plus:") {
                        try? await Task.sleep(for: .seconds(0.6))
                        model.askForPlus(PlusFeature(rawValue: String(sheet.dropFirst(5))))
                    }
                    // Screenshots of the question asked before the first message goes to an agent
                    // (`-TrekSheet sharing`, with `-TrekOpen <thread>` for that thread's agent):
                    // the demo never asks by itself, since nothing it's sent leaves the phone.
                    if Launch.sheet == "sharing" {
                        for _ in 0..<20 where model.threads.isEmpty { try? await Task.sleep(for: .seconds(0.25)) }
                        try? await Task.sleep(for: .seconds(0.8))
                        let tid = Launch.open.map { model.qualified($0) }
                        model.sharingAsk = SharingAsk(recipient: tid.map { model.sharingRecipient(thread: $0) } ?? SharingRecipient(),
                                                      machine: tid.flatMap { model.hostName(of: $0) } ?? model.selected?.name ?? "your computer")
                    }
                    #if DEBUG
                    // Scripted live screenshots only (ios/scripts/live-screenshots.sh): pair
                    // without the sheet. Debug builds, launch arguments: never from a link.
                    if let s = Launch.pairNow, let link = PairingLink(s) {
                        model.pair(address: link.address, alternates: link.alternates, code: link.code, transport: link.transport, hostId: link.hostId)
                    }
                    // Screenshots of an update under way: "Update now", once the demo Mac has said
                    // what it offers (`-TrekDemoUpdateNow YES`).
                    if UserDefaults.standard.bool(forKey: "TrekDemoUpdateNow") {
                        for _ in 0..<60 where model.appUpdate == nil { try? await Task.sleep(for: .seconds(0.5)) }
                        if let update = model.appUpdate { model.updatePhone(update) }
                    }
                    // Screenshots of a machine that can't be reached, its banner over the threads
                    // (`-TrekDemoOffline demo-pc`, or a machine's name): once the demo has connected.
                    if let which = Launch.demoOffline {
                        try? await Task.sleep(for: .seconds(0.6))
                        if let link = model.links.first(where: { $0.id == which || $0.name == which }) {
                            // Silent since the start: the name a pairing would have kept.
                            if link.host == nil { link.host = (link.backend as? MockHost)?.host }
                            link.connectionDetail = "This Wi-Fi may not let devices see each other. Tailscale didn't answer either: is it on, on this \(ThisDevice.noun) and on the Mac?"
                            // `-TrekDemoAsleep YES`: it said it was going to sleep, on battery.
                            if UserDefaults.standard.bool(forKey: "TrekDemoAsleep") {
                                link.hears(power: HostPower(pauses: true, onBattery: true))
                                link.saysItSleeps()
                            }
                            link.connection = .offline("")
                        }
                    }
                    // The banners for a machine that can't be used (`-TrekDemoConnection identity`,
                    // `refused`, `connecting`, `local-network`, `offline`), once the demo has connected.
                    if let how = Launch.demoConnection {
                        try? await Task.sleep(for: .seconds(0.6))
                        if let link = model.links.first {
                            switch how {
                            case "identity": link.connection = .identityChanged(expected: "B138-0087", seen: "7F21-C4D0")
                            case "refused": link.connection = .unauthorized("This Mac no longer knows this \(ThisDevice.noun). Pair again to carry on.")
                            case "connecting":
                                link.connectionDetail = "Looking for \(link.name) on this Wi-Fi…"
                                link.connection = .connecting
                            case "local-network":
                                let s = ReachStatus.searching(ReachFacts(mac: link.name, path: NetworkPath(kind: .wifi), localDenied: true))
                                link.connectionDetail = s.text
                                link.detailOpensSettings = s.opensSettings
                                link.connection = .offline(s.text)
                            default:
                                link.connectionDetail = "This Wi-Fi may not let devices see each other. Trying Tailscale…"
                                link.connection = .offline("")
                            }
                        }
                    }
                    #endif
                }
                .onChange(of: model.links.count) { Task { await setUpCloudPush() } }
                .onChange(of: phase) { if phase == .active { Task { await setUpCloudPush() } } }
                .onOpenURL { url in
                    // A notification from a Mac: open its thread, on the machine it names.
                    if model.openNotification(url) { return }
                    // A thread's link from an answer (`trek://thread/<id>`).
                    if model.open(link: url) { return }
                    // Never pairs by itself: the link waits in a confirmation sheet.
                    if let link = PairingLink(url.absoluteString) {
                        model.offer(link)
                    } else if url.scheme == "trek" {
                        model.show("That pairing link is incomplete or damaged. Scan the code on your Mac again.", error: true)
                    }
                }
        }
    }
}

/// Launch arguments for demos and screenshots, e.g. `-TrekDemo YES -TrekOpen t-flaky -TrekAppearance dark`.
enum Launch {
    static var demo: Bool { UserDefaults.standard.bool(forKey: "TrekDemo") }
    /// A second demo machine, on Windows (`-TrekDemoPC YES`).
    static var demoPC: Bool { UserDefaults.standard.bool(forKey: "TrekDemoPC") }
    /// Seconds between messages the demo sends into the opened thread (`-TrekDemoChat 6`).
    static var demoChat: Double { UserDefaults.standard.double(forKey: "TrekDemoChat") }
    static var open: String? { UserDefaults.standard.string(forKey: "TrekOpen") }
    /// Seconds to wait before opening `open`, as if tapped once the app has settled (to measure).
    static var openDelay: Double { UserDefaults.standard.double(forKey: "TrekOpenDelay") }
    /// What `-TrekTab local-models` searches Hugging Face for (`-TrekHub qwen`).
    static var hubQuery: String? { UserDefaults.standard.string(forKey: "TrekHub") }
    /// `basecamp`, `usage`, `notes`, `study`, `bots`, `connections` (Settings), `settings`,
    /// `appearance`, `feedback`, `page-sites`, `search`, or this device's `models`, `chatgpt`,
    /// `local-models`, `providers`, `provider:<id>`, `subscriptions`, `server`.
    static var tab: String? { UserDefaults.standard.string(forKey: "TrekTab") }
    /// A note to open on the Notes tab.
    static var note: String? { UserDefaults.standard.string(forKey: "TrekNote") }
    static var sheet: String? { UserDefaults.standard.string(forKey: "TrekSheet") }
    /// With `-TrekTab bots`: the bot whose chat to open, by its id (`-TrekBot bot-tg`).
    static var bot: String? { UserDefaults.standard.string(forKey: "TrekBot") }
    /// With `-TrekTab bots`, for a picture: `page` brings up the page of the bot whose chat
    /// opens (`-TrekBot`, or the one bot), `new` opens New bot.
    static var botShows: String? { UserDefaults.standard.string(forKey: "TrekBotShows") }
    /// With `-TrekBotShows new`: the kind whose form opens (`-TrekBotKind flaky`).
    static var botKind: String? { UserDefaults.standard.string(forKey: "TrekBotKind") }
    /// With `-TrekSheet side`: what's asked in the side chat, as if `/side <this>` had been sent.
    static var sideAsk: String? { UserDefaults.standard.string(forKey: "TrekSideAsk") }
    /// Text typed in Search, for screenshots.
    static var search: String? { UserDefaults.standard.string(forKey: "TrekSearch") }
    /// Sections of the thread list to start folded, comma-separated ("Pinned,Needs you",
    /// "project:p1"); "-Settled" starts Settled open.
    static var folded: Set<String> { Set((UserDefaults.standard.string(forKey: "TrekFolded") ?? "").split(separator: ",").map(String.init)) }
    /// The thread list's grouping for screenshots: `project` or `status`.
    static var grouping: String? { UserDefaults.standard.string(forKey: "TrekGrouping") }
    static var appearance: String? { UserDefaults.standard.string(forKey: "TrekAppearance") }
    /// A text size for screenshots: `small`, `large`, `xxLarge`…
    static var textSize: String? { UserDefaults.standard.string(forKey: "TrekTextSize") }
    static var expandAll: Bool { UserDefaults.standard.bool(forKey: "TrekExpand") }
    static var link: String? { UserDefaults.standard.string(forKey: "TrekLink") }
    static var pairNow: String? { UserDefaults.standard.string(forKey: "TrekPair") }
    /// Debug builds: a Mac paired at this address, saved before boot (`-TrekSeedPaired host:port`).
    static var seedPaired: String? { UserDefaults.standard.string(forKey: "TrekSeedPaired") }
    /// Debug builds: the demo Mac beside this device, as a paired computer outside the demo, where
    /// what's free and what's Plus holds (`-TrekDemoComputer YES`).
    static var demoComputer: Bool {
        #if DEBUG
        UserDefaults.standard.bool(forKey: "TrekDemoComputer")
        #else
        false
        #endif
    }
    /// A demo machine shown as unreachable, with its banner (debug builds): its id or name.
    static var demoOffline: String? {
        #if DEBUG
        UserDefaults.standard.string(forKey: "TrekDemoOffline")
        #else
        nil
        #endif
    }
    /// With `demoOffline`: that machine hasn't answered since the app started, rather than gone
    /// after it had (`-TrekDemoSilent YES`).
    static var demoSilent: Bool { demoOffline != nil && UserDefaults.standard.bool(forKey: "TrekDemoSilent") }
    /// A demo thread whose transcript the demo Mac doesn't send the first time it's opened (debug
    /// builds): the reply's wait runs out and the thread says it couldn't be loaded.
    static var demoNoAnswer: String? {
        #if DEBUG
        UserDefaults.standard.string(forKey: "TrekDemoNoAnswer")
        #else
        nil
        #endif
    }
    /// Seconds the demo's machine takes to answer again after the app comes back from the
    /// background (debug builds): its connection goes when the app leaves the front, as iOS closes
    /// it, as when a notification is tapped a while later.
    static var demoReconnect: Double {
        #if DEBUG
        UserDefaults.standard.double(forKey: "TrekDemoReconnect")
        #else
        0
        #endif
    }
    /// How the demo's machine can't be used, with its banner (debug builds).
    static var demoConnection: String? {
        #if DEBUG
        UserDefaults.standard.string(forKey: "TrekDemoConnection")
        #else
        nil
        #endif
    }
    /// An iPad's sidebar starts hidden (`-TrekSidebar hidden`), for screenshots.
    static var sidebarHidden: Bool {
        #if DEBUG
        UserDefaults.standard.string(forKey: "TrekSidebar") == "hidden"
        #else
        false
        #endif
    }

    #if DEBUG
    /// Screenshots of a narrow iPad window (debug builds): `-TrekNarrow YES` gives the window
    /// compact width, as a narrow Split View or Slide Over window has it.
    static func applyWindow() {
        guard UserDefaults.standard.bool(forKey: "TrekNarrow") else { return }
        for case let scene as UIWindowScene in UIApplication.shared.connectedScenes {
            for window in scene.windows { window.traitOverrides.horizontalSizeClass = .compact }
        }
    }
    #endif
}

#if DEBUG
/// Screenshots of an iPad in landscape (debug builds), which a script can't turn the simulator
/// to: `-TrekCanvas 1376x1032` lays the app out at that size (a 13-inch iPad on its side) and
/// scales it to fit the screen's width.
struct DebugCanvas: ViewModifier {
    static let size: CGSize? = {
        let parts = (UserDefaults.standard.string(forKey: "TrekCanvas") ?? "").split(separator: "x").compactMap { Double($0) }
        return parts.count == 2 ? CGSize(width: parts[0], height: parts[1]) : nil
    }()

    func body(content: Content) -> some View {
        if let size = Self.size {
            GeometryReader { geo in
                let scale = min(1, geo.size.width / size.width)
                content
                    .frame(width: size.width, height: size.height)
                    .scaleEffect(scale)
                    .frame(width: size.width * scale, height: size.height * scale)
                    .clipped()
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
            }
            .ignoresSafeArea()
            .background(Color.black)
        } else {
            content
        }
    }
}
#endif

enum MainTab: Hashable {
    case threads, basecamp, notes, settings, search
    /// The computer's Bots (`IntegrationPlace`) and Study (`StudyPlace`); Connections are in
    /// Settings.
    case bots, study
}

struct RootView: View {
    @Environment(AppModel.self) private var model
    @Environment(\.scenePhase) private var scenePhase
    @AppStorage(AppearanceKey.theme) private var appearance = ThemeChoice.system.rawValue
    @AppStorage(AppearanceKey.textSize) private var textSize = TextSizeChoice.system.rawValue
    @AppStorage(AppearanceKey.calm) private var calm = false
    @AppStorage(AppearanceKey.compact) private var compact = false

    var body: some View {
        @Bindable var model = model
        Group {
            #if DEBUG
            if UserDefaults.standard.bool(forKey: "TrekGallery") {
                DesignGallery()
            } else if !model.booted {
                Trek.background.ignoresSafeArea()
            } else if model.mode == .unpaired {
                PairingView()
                    .transition(.opacity)
            } else {
                MainView()
                    .modifier(DebugCanvas())
                    .transition(.opacity)
            }
            #else
            if !model.booted {
                Trek.background.ignoresSafeArea()
            } else if model.mode == .unpaired {
                PairingView()
                    .transition(.opacity)
            } else {
                MainView()
                    .transition(.opacity)
            }
            #endif
        }
        .animation(.smooth, value: model.mode)
        // Back in front: iOS shut the connection while the app was away, and waiting out a
        // retry (or a ping) before saying so would show stale threads as live.
        .onChange(of: scenePhase) { _, phase in
            if phase == .active {
                model.foregrounded()
                if ProcessInfo.processInfo.environment["XCTestConfigurationFilePath"] == nil {
                    Task { await model.plus.refresh() }
                }
                // An icon picked in an earlier version that this one no longer ships.
                AppIconChoice.dropRetired()
            }
            // Under the app switcher, a call or Control Centre: nothing is being read meanwhile.
            if phase == .inactive { model.resignedActive() }
            if phase == .background { model.backgrounded() }
        }
        // Started by iOS in the background (a Live Activity's button): no change of phase says
        // so, and nothing is being read.
        .onAppear { if scenePhase == .background { model.sceneActive = false } }
        .overlay(alignment: .top) { ToastOverlay() }
        .tint(Trek.foreground)
        .font(.ui(.body))
        .sheet(item: $model.pendingLink) { link in
            PairingConfirmSheet(link: link)
        }
        // Trek Plus, when something asks for it (AppModel+Plus.swift). Sheets that can ask have their own.
        .showsPaywall()
        // Plus has ended (StoreKit said so this launch, not just the last answer kept): an icon of
        // Plus's goes back to the app's own. iOS says so with an alert of its own, once.
        // `initial`: already so when this first appears (StoreKit answered before the window came).
        .onChange(of: model.plus.resolved && !model.allows(.themes), initial: true) { _, lapsed in
            let app = UIApplication.shared
            if lapsed, app.supportsAlternateIcons, app.alternateIconName != nil { app.setAlternateIconName(nil) }
        }
        // Before the first message goes to an agent (Sharing.swift). Sheets that send have their
        // own, since this one can't come up over them.
        .asksBeforeSharing()
        // "Pair again" on a machine that refused this iPhone: its old pairing stays until the new
        // one replaces it.
        .sheet(item: $model.pairingAgain) { machine in
            ScannerSheet(again: machine) { link in
                model.pairingAgain = nil
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) { model.offer(link) }
            }
        }
        .preferredColorScheme(scheme)
        .modifier(TextSizeModifier(size: TextSizeChoice(rawValue: Launch.textSize ?? textSize)?.dynamicType))
        // A theme that holds still is Trek's Reduce motion; a compact one has compact rows.
        .environment(\.trekCalm, calm || look.look.motion == .still)
        .environment(\.compactRows, compact || look.look.density == .compact)
        .modifier(LookFollower(followed: model.booted ? model.followedLook : nil, plus: model.allows(.themes)))
        .modifier(MotionPace(scale: look.look.motion.scale))
    }

    private var look: LookStore { LookStore.shared }

    private var scheme: ColorScheme? {
        ThemeChoice(rawValue: Launch.appearance ?? appearance)?.scheme
    }
}

/// Keeps `LookStore` up to date: Settings › Appearance's theme and art, and the look of the
/// computer "Match your Mac" follows.
private struct LookFollower: ViewModifier {
    /// Nil until the pairings have been read: the look kept from last time stays meanwhile.
    var followed: FollowedLook?
    /// Trek Plus's themes and art are allowed: without, Match your Mac's are shown, and what was
    /// picked is kept for when Plus is back.
    var plus: Bool
    @AppStorage(AppearanceKey.trekTheme) private var theme = AppearanceKey.matchMac
    @AppStorage(AppearanceKey.background) private var art = AppearanceKey.matchMac
    @AppStorage(AppearanceKey.placement) private var placement = ArtPlacement.newThread.rawValue
    @AppStorage(AppearanceKey.dim) private var dim = 0.35
    @MotionAllowed private var motion

    func body(content: Content) -> some View {
        content
            .onChange(of: plus, initial: true) { _, plus in change { LookStore.shared.allowPicks(plus) } }
            .onChange(of: followed, initial: true) { _, now in if let now { change { LookStore.shared.follow(now) } } }
            .onChange(of: [theme, art, placement, "\(dim)"]) { _, _ in change { LookStore.shared.refresh() } }
    }

    /// A new look comes in over the old one, quickly, unless motion is turned down.
    private func change(_ body: () -> Void) {
        withAnimation(motion ? .easeInOut(duration: 0.3) : nil, body)
    }
}

/// The theme's pace: Console's brisk motion takes three quarters of the designed time, Journal's
/// and Alpenglow's calm a third longer, as on the Mac. Every animation under the root runs at it
/// (still is Reduce motion's, `trekCalm`).
struct MotionPace: ViewModifier {
    var scale: Double

    func body(content: Content) -> some View {
        content.transaction { t in
            guard scale > 0, scale != 1, let a = t.animation else { return }
            t.animation = a.speed(1 / scale)
        }
    }
}

/// Pins Dynamic Type to the size chosen in Settings, or leaves the iPhone's own.
private struct TextSizeModifier: ViewModifier {
    var size: DynamicTypeSize?

    func body(content: Content) -> some View {
        Group {
            if let size { content.dynamicTypeSize(size) } else { content }
        }
        // Sheets are hosted apart from this view and take their size from the window, so the
        // window is told too: without it New thread, the model picker and Git stayed at the
        // iPhone's own size while the thread behind them grew.
        .onChange(of: size, initial: true) { _, size in Self.pin(size) }
    }

    private static func pin(_ size: DynamicTypeSize?) {
        for case let scene as UIWindowScene in UIApplication.shared.connectedScenes {
            for window in scene.windows {
                if let size {
                    window.traitOverrides.preferredContentSizeCategory = UIContentSizeCategory(size)
                } else if window.traitOverrides.contains(UITraitPreferredContentSizeCategory.self) {
                    window.traitOverrides.remove(UITraitPreferredContentSizeCategory.self)
                }
            }
        }
    }
}

struct MainView: View {
    @Environment(AppModel.self) private var model
    @State private var tab: MainTab = .threads
    @State private var path: [String] = []
    @State private var basecampPath: [BasecampRoute] = []
    @State private var notesPath: [String] = []
    @State private var searchPath: [String] = []
    @State private var showNew = false
    @Namespace private var growing
    /// A thread asked for from another tab, until the Threads tab is on screen to push it.
    @State private var pendingOpen: String?
    @Environment(\.horizontalSizeClass) private var sizeClass

    /// No "New thread" while the Mac can't be trusted or has refused this iPhone.
    private var canStartThreads: Bool {
        switch model.connection {
        case .identityChanged, .unauthorized: false
        default: true
        }
    }

    var body: some View {
        Group {
            // An iPad (or a wide window of one): one sidebar, as the Mac has, holding the threads
            // and the way to Basecamp, Notes, Study, Bots, Search and Settings; what's picked fills the rest.
            // No tab bar there: tabs and a sidebar of tabs beside the list's own sidebar made two
            // columns of navigation and four sidebar buttons.
            if sizeClass == .regular {
                ThreadsView(path: $path, showNew: $showNew, place: $tab) { AnyView(placeView($0)) }
            } else {
                tabs
            }
        }
        // An iPad starts a thread in the pane beside its list (`ThreadsView.split`), not a sheet;
        // the sheet is the iPhone's, and the paywall's on both.
        .sheet(isPresented: Binding(get: { showNew && !(sizeClass == .regular && model.allows(.newThreads)) }, set: { showNew = $0 }),
               onDismiss: {
                   // Closed by Plus arriving on an iPad too (the pane takes over): asked for no longer.
                   if sizeClass == .regular { showNew = false }
                   // Asked for again while it was closing: that request keeps its project.
                   if !showNew { model.newThreadProject = nil }
               }) {
            // Out of the pill over the tab bar, where there is one.
            let project = model.newThreadProject
            NewThreadSheet(project: project, on: project.flatMap(model.link(for:))) { open($0) }.grows(from: .newThread, in: growing)
        }
        .onAppear {
            switch Launch.tab {
            case "basecamp": tab = .basecamp
            case "usage":
                tab = .basecamp
                basecampPath = [.usage]
            case "notes": tab = .notes
            case "bots": tab = sizeClass == .regular ? .bots : .basecamp
                if sizeClass != .regular { basecampPath = [.integration(.bots)] }
            case "study": tab = sizeClass == .regular ? .study : .basecamp
                if sizeClass != .regular { basecampPath = [.study] }
            // In Settings, under "Bots and connections".
            case "connections": tab = .settings
            case "settings", "appearance", "feedback", "page-sites", "models", "local-models", "chatgpt", "providers", "subscriptions", "server": tab = .settings
            case let t? where t.hasPrefix("provider:"): tab = .settings
            case "search": tab = .search
            default: break
            }
            if let open = Launch.open {
                if Launch.openDelay > 0 {
                    // Measuring: open each thread listed in turn, `openDelay` seconds apart, back to
                    // the list in between (the first warms the app up; the later ones are typical).
                    for (i, tid) in open.split(separator: ",").map(String.init).enumerated() {
                        let at = Launch.openDelay * Double(i + 1)
                        DispatchQueue.main.asyncAfter(deadline: .now() + at - 1) { path = [] }
                        DispatchQueue.main.asyncAfter(deadline: .now() + at) {
                            Perf.navigated = Perf.now
                            path = [model.qualified(tid)]
                        }
                    }
                } else {
                    path = [model.qualified(open)]
                }
            }
            if let note = Launch.note {
                tab = .notes
                notesPath = [model.qualified(note)]
            }
            if Launch.sheet == "new" || Launch.sheet == "new-model" { showNew = true }
            openRequested()
        }
        .onChange(of: model.openRequest) { openRequested() }
        // An iPad window narrowed to compact width has tabs, not the sidebar's places: Study and
        // Bots move to Basecamp's pages (the Threads tab without a computer for Basecamp).
        .onChange(of: sizeClass) {
            guard sizeClass != .regular, tab == .study || tab == .bots else { return }
            let route: BasecampRoute = tab == .study ? .study : .integration(.bots)
            if model.links.contains(where: { !$0.isPhone }) {
                tab = .basecamp
                basecampPath = [route]
            } else {
                tab = .threads
            }
        }
    }

    /// An iPhone, or an iPad window narrowed to compact width: the tabs.
    private var tabs: some View {
        TabView(selection: $tab.timed("tab switch")) {
            Tab("Threads", image: TrekSymbol.threads, value: MainTab.threads) {
                ThreadsView(path: $path, showNew: $showNew, pendingOpen: $pendingOpen)
            }
            .badge(model.needsYouCount)
            // A computer's dashboard: there with one paired (or the demo's).
            if model.links.contains(where: { !$0.isPhone }) {
                Tab("Basecamp", image: TrekSymbol.basecamp, value: MainTab.basecamp) {
                    BasecampView(path: $basecampPath, showNew: $showNew)
                }
            }
            Tab("Notes", image: TrekSymbol.notes, value: MainTab.notes) {
                NotesView(path: $notesPath)
            }
            Tab("Settings", image: TrekSymbol.settings, value: MainTab.settings) {
                SettingsView()
            }
            Tab(value: MainTab.search, role: .search) {
                SearchView(path: $searchPath)
            }
        }
        .tabBarMinimizeBehavior(.onScrollDown)
        // The accessory stays on every tab. Shown on Threads alone, it left the bar to shrink to
        // its tabs on the others, and the bar resizing under the moving selection sent the
        // selection through Search on its way from Threads to Settings.
        .modifier(NewThreadAccessoryModifier(enabled: !inside && canStartThreads) {
            NewThreadAccessory(working: model.workingCount, needsYou: model.needsYouCount) { showNew = true }
                .growsSheet(.newThread, in: growing)
        })
    }

    /// What a place other than Threads shows beside an iPad's sidebar.
    @ViewBuilder
    private func placeView(_ place: MainTab) -> some View {
        switch place {
        case .basecamp: BasecampView(path: $basecampPath, showNew: $showNew)
        case .notes: NotesView(path: $notesPath, stacked: true)
        case .settings: SettingsView()
        case .search: SearchView(path: $searchPath)
        case .bots: NavigationStack { IntegrationPlace(kind: .bots).bringsSidebarBack() }
        case .study: NavigationStack {
            StudyPlace { tid in
                tab = .threads
                path = [tid]
            }
            .bringsSidebarBack()
        }
        case .threads: EmptyView()
        }
    }
}

extension MainView {
    /// In a thread or a note (the tab bar hides there, and the pill with it).
    fileprivate var inside: Bool {
        // A bot's chat and New bot aren't in any of these paths (Bots opens under Basecamp, in
        // Settings or as a place of its own), and have a foot of their own as a thread does.
        if !model.botFoots.isEmpty, tab != .threads { return true }
        return switch tab {
        case .threads: !path.isEmpty
        case .basecamp: basecampPath.contains { if case .thread = $0 { true } else { false } }
        case .notes: !notesPath.isEmpty
        // A thread opened from a result: without this the pill stayed under its composer.
        case .search: !searchPath.isEmpty
        case .settings, .bots, .study: false
        }
    }

    /// Bring up the thread a notification asked for.
    fileprivate func openRequested() {
        guard let id = model.openRequest else { return }
        model.openRequest = nil
        showNew = false
        open(id)
    }

    /// Show a thread on the Threads tab. An iPad's sidebar opens it at once. An iPhone's tabs hand it
    /// to the Threads stack, which pushes it once that tab is on screen (`ThreadsView.stack`):
    /// pushed during the tab switch, it came up a frozen page.
    fileprivate func open(_ id: String) {
        guard sizeClass != .regular else {
            tab = .threads
            path = [id]
            return
        }
        pendingOpen = id
        tab = .threads
    }
}

/// Shows the accessory on the Threads list only (iOS 26.1+); on 26.0 it stays on everywhere.
/// Compact width only: regular width (an iPad) has no tab bar, and the sidebar's compose button.
struct NewThreadAccessoryModifier<Accessory: View>: ViewModifier {
    var enabled: Bool
    @ViewBuilder var accessory: () -> Accessory

    func body(content: Content) -> some View {
        if #available(iOS 26.1, *) {
            content.tabViewBottomAccessory(isEnabled: enabled, content: accessory)
        } else {
            content.tabViewBottomAccessory(content: accessory)
        }
    }
}

/// The glass pill above the tab bar: start a new thread, how many agents are at work, and a hand
/// for the threads waiting on you that takes you to them.
struct NewThreadAccessory: View {
    var working: Int
    var needsYou: Int
    var action: () -> Void
    @Environment(AppModel.self) private var model
    @Environment(\.tabViewBottomAccessoryPlacement) private var placement
    /// More than one waits: which to open.
    @State private var choosing: [ThreadSummary] = []

    var body: some View {
        HStack(spacing: 10) {
            Button(action: action) {
                HStack(spacing: 10) {
                    Image(symbol: TrekSymbol.newThread)
                        .font(.system(size: 15, weight: .semibold))
                        .foregroundStyle(Trek.foreground)
                    Text("New thread")
                        .font(.ui(.body).weight(.medium))
                        .foregroundStyle(Trek.foreground)
                        // On one line beside "Can't reach …", which is the one to be cut short.
                        .fixedSize()
                    Spacer(minLength: 8)
                }
                .frame(maxHeight: .infinity)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("New thread")
            if placement != .inline {
                if needsYou > 0 {
                    Button(action: openWaiting) {
                        Label("\(needsYou)", symbol: TrekSymbol.needsYou)
                            .font(.ui(.footnote).weight(.semibold))
                            .contentTransition(.numericText(value: Double(needsYou)))
                            .foregroundStyle(Trek.needsYou)
                            .labelStyle(.titleAndIcon)
                            .padding(.horizontal, 8)
                            .frame(maxHeight: .infinity)
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("\(needsYou) waiting on you")
                    .accessibilityHint(needsYou == 1 ? "Opens it" : "Lists them")
                }
                if !away.isEmpty {
                    // Every tab has this pill, so it's where a machine that can't be reached is said:
                    // beacons for work the phone can no longer see would claim more than it knows.
                    HStack(spacing: 6) {
                        Image(symbol: away.allSatisfy(\.notLetIn) ? TrekSymbol.alert : "wifi.exclamationmark").foregroundStyle(Trek.caution)
                        Text(Self.away(away)).font(.ui(.footnote).weight(.medium)).foregroundStyle(Trek.muted).lineLimit(1)
                    }
                    .accessibilityElement(children: .combine)
                } else if working > 0 {
                    HStack(spacing: 6) {
                        BeaconDot(color: Trek.working, pulses: true, size: 6)
                        Text("\(working) working").font(.ui(.footnote).weight(.medium)).foregroundStyle(Trek.muted)
                            .contentTransition(.numericText(value: Double(working)))
                    }
                    .accessibilityElement(children: .combine)
                }
            }
        }
        .padding(.leading, 18)
        .padding(.trailing, 14)
        .barText()
        // The lists' fades hang from this edge, the bars expanded or folded (`BottomBars`).
        .reportsBottomBarsTop()
        .confirmationDialog("Waiting on you", isPresented: Binding(get: { !choosing.isEmpty }, set: { if !$0 { choosing = [] } }),
                            titleVisibility: .visible) {
            ForEach(choosing.prefix(8)) { t in
                Button("\(t.title) · \(Self.why(t))") { model.openRequest = t.id }
            }
        }
    }

    /// "Can't reach Alex's Mac", "Not let in yet" by one that answers, or how many machines can't be
    /// reached.
    static func away(_ links: [HostLink]) -> String {
        if links.count == 1, links[0].notLetIn { return "Not let in yet" }
        return links.count == 1 ? "Can't reach \(MachineTag.short(links[0].name))" : "\(links.count) machines offline"
    }

    private var away: [HostLink] { model.unreachable }

    /// One thread waiting: open it. More: say which.
    private func openWaiting() {
        let waiting = model.waitingOnYou
        if waiting.count == 1, let t = waiting.first {
            model.openRequest = t.id
        } else {
            choosing = waiting
        }
    }

    /// "Approval", "Failed"…: what it waits on, as its row says.
    private static func why(_ t: ThreadSummary) -> String {
        StatusLook.of(t)?.label ?? "Needs you"
    }
}
