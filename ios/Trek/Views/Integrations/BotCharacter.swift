import SwiftUI

/// A bot's picture, wherever one is drawn: its character when it has one this app can draw
/// (`BotFigure`), and otherwise the picture the computer sends for it, as for a bot from another
/// platform or a character a newer computer names.
struct BotCharacter: View {
    var bot: BotRow
    var link: HostLink
    /// The side of its square, in points.
    var size: CGFloat
    /// Whether VoiceOver says its name and how it stands. Not beside text that says so already.
    var spoken = true
    /// The one a screen is about (the top of a chat, a bot's page): it also breathes and waves.
    var lively = false
    /// It stands in a bar, which nothing scrolls out of view (`BotFigure.pinned`).
    var pinned = false

    init(_ bot: BotRow, link: HostLink, size: CGFloat, spoken: Bool = true, lively: Bool = false, pinned: Bool = false) {
        (self.bot, self.link, self.size, self.spoken, self.lively, self.pinned) = (bot, link, size, spoken, lively, pinned)
    }

    private var label: String? {
        spoken ? [bot.name, bot.words].filter { !$0.isEmpty }.joined(separator: ", ") : nil
    }

    /// Its character, or nil when it has none this app can draw.
    var figure: BotFigure? {
        guard let look = bot.look, BotCast.all.contains(look.character) else { return nil }
        return BotFigure(character: look.character, dressed: look.dressed == true, mood: look.mood, unread: bot.unread,
                         size: size, id: bot.id, label: label, lively: lively, pinned: pinned)
    }

    var body: some View {
        if let figure {
            figure
        } else {
            BotAvatar(hash: bot.avatar, bot: bot.id, link: link, size: size)
                .accessibilityElement(children: .ignore)
                .accessibilityLabel(label ?? "")
                .accessibilityAddTraits(.isImage)
                .accessibilityHidden(label == nil)
        }
    }
}

/// One of Trek's characters, standing for a bot: its picture says how the bot stands. At rest it
/// blinks and now and then glances aside, at the calm pace of the computer's Bots page; a change
/// of pose is soft; as it finishes it smiles for a moment. The one a screen is about (a bot's
/// page, the top of its chat) also breathes, very slightly, and waves once as it comes to need
/// you; a list's rows don't.
///
/// It is still with Reduce Motion or Trek's own calm setting, while the app isn't in front, and
/// out of view. It holds its pictures only while it's in view (`BotPoseStore`), and every
/// character on screen moves on one clock (`BotClock`), not on a timer of its own.
struct BotFigure: View {
    /// `BotCast.all` names those there are pictures of.
    var character: String
    var dressed = false
    var mood: BotMood = .idle
    /// Something new waits in its chat.
    var unread = 0
    /// The side of its square, in points.
    var size: CGFloat
    /// What sets its blinks apart from its neighbours': the bot's id.
    var id: String
    /// What VoiceOver says: the bot's name and how it stands. Nil beside text that says so already.
    var label: String?
    /// It breathes, and waves as it comes to need you.
    var lively = false
    /// It stands in a bar: in view for as long as it is there. A bar lays its items out off
    /// their place first, and the word that one is out of view came then, with no word after
    /// it that it was back: the figure held no picture, and its place in the bar stayed empty.
    var pinned = false

    @State private var drawn: Drawn?
    @State private var held: Set<BotPoseKey> = []
    @State private var watched: UInt32?
    @State private var appeared = false
    @State private var inView = true
    /// Until when it smiles, on the clock's time.
    @State private var smilesUntil: TimeInterval?
    /// It came to need you while it stood here, and waves as that picture is drawn.
    @State private var waves = false
    @Environment(\.scenePhase) private var phase
    @MotionAllowed private var motion

    private struct Drawn: Equatable {
        var key: BotPoseKey
        var picture: BotPicture
    }

    /// How long it smiles as its work is done, as on the computer.
    static let smile: TimeInterval = 3.2

    private var store: BotPoseStore { .shared }
    private var clock: BotClock { .shared }

    private var visible: Bool { appeared && (inView || pinned) }
    private var live: Bool { visible && phase == .active && motion }
    private var fit: CGFloat { BotCast.fit(character) }

    private var pose: BotPose {
        if mood == .happy, let smilesUntil {
            // Read, so the clock's word that the moment has passed draws this again.
            _ = clock.passed
            if clock.now() < smilesUntil { return .happy }
        }
        return .standing(mood: mood, unread: unread)
    }

    private func key(_ pose: BotPose) -> BotPoseKey {
        BotPoseKey(character: character, dressed: dressed, pose: pose, large: size * fit > 64)
    }

    private var wanted: BotPoseKey { key(pose) }
    /// Its eyes move: at rest, in view, in front, and allowed to.
    private var blinks: Bool { live && pose == .open && !store.eyesRest }

    /// The pictures it needs now: none out of view.
    private var needs: Set<BotPoseKey> {
        guard visible else { return [] }
        var keys: Set<BotPoseKey> = [wanted]
        if blinks { keys.formUnion([BotPose.blink, .left, .right].map { key($0) }) }
        return keys
    }

    var body: some View {
        ZStack {
            if let drawn {
                picture(drawn)
                    .id(drawn.key)
                    .transition(.asymmetric(insertion: .opacity.combined(with: .scale(scale: 0.96, anchor: BotCast.feet)),
                                            removal: .opacity))
            }
        }
        .frame(width: size, height: size)
        .scaleEffect(fit, anchor: BotCast.feet)
        .onAppear { appeared = true }
        .onDisappear(perform: leave)
        .onScrollVisibilityChange(threshold: 0.01) { inView = $0 }
        .onChange(of: needs, initial: true) { hold() }
        .onChange(of: store.pictures[wanted] != nil) { settle() }
        .onChange(of: blinks, initial: true) { watch() }
        .onChange(of: live) { _, moving in if !moving { waves = false } }
        .onChange(of: mood) { was, now in
            // It smiles when it turns happy in view, not for having been happy all along.
            if now == .happy, was != .happy, live {
                let until = clock.now() + Self.smile
                smilesUntil = until
                clock.wake(at: until)
            } else if now != .happy {
                smilesUntil = nil
            }
            waves = now == .alert && live && lively
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(label ?? "")
        .accessibilityAddTraits(.isImage)
        .accessibilityHidden(label == nil)
    }

    private func picture(_ drawn: Drawn) -> some View {
        let seed = BotEyes.seed(id)
        // Eyes shut and open at once: the layers they're drawn on don't fade.
        let eyes = drawn.key.pose == .open && blinks ? clock.eyes[seed].flatMap { store.pictures[key($0)] } : nil
        return BotPortrait(picture: drawn.picture.image, eyes: eyes,
                           breath: lively && live ? BotBreath.of(drawn.key.pose) : nil,
                           waves: live && waves && drawn.key.pose == .needsYou,
                           turned: seed & 1 == 1)
            .frame(width: size, height: size)
    }

    /// Takes hold of the pictures it needs and lets go of the others.
    private func hold() {
        let needs = self.needs
        for key in needs.subtracting(held) { store.hold(key) }
        for key in held.subtracting(needs) { store.release(key) }
        held = needs
        if !visible {
            drawn = nil
            waves = false
        }
        settle()
    }

    /// Draws the pose it's in once its picture is decoded: softly, when something stood there.
    /// A row that comes back into view draws how it last stood until then, so it's never empty.
    private func settle() {
        guard visible, drawn?.key != wanted else { return }
        guard let picture = store.pictures[wanted] else {
            if drawn == nil, let last = store.last(for: wanted) { drawn = Drawn(key: last.key, picture: last.picture) }
            return
        }
        let next = Drawn(key: wanted, picture: picture)
        if drawn == nil || !live {
            drawn = next
        } else {
            withAnimation(.spring(duration: 0.45, bounce: 0.2)) { drawn = next }
        }
    }

    /// Joins the clock while its eyes move, and leaves it when they don't.
    private func watch() {
        let seed = blinks ? BotEyes.seed(id) : nil
        guard seed != watched else { return }
        if let watched { clock.unwatch(watched) }
        if let seed { clock.watch(seed) }
        watched = seed
    }

    private func leave() {
        appeared = false
        for key in held { store.release(key) }
        held = []
        drawn = nil
        waves = false
        if let watched { clock.unwatch(watched) }
        watched = nil
    }
}
