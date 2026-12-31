#if DEBUG
import SwiftUI

/// Debug builds only (`-TrekGallery YES -TrekGalleryPage bots`): Trek's eight characters at the
/// size of a list's row and at the size of a bot's page, plain or dressed, in each mood, for
/// screenshots and design review. Left at rest they blink and glance, and the big ones breathe;
/// change the mood to see one pose give way to the next, and to Alert to see the big ones wave.
/// For a picture of one screen: `-TrekBotPart row` or `page` shows that size alone, without the
/// controls, and `-TrekBotMood <name>` (and `-TrekBotPlain YES`) says how they stand.
struct BotGallery: View {
    static let moods: [BotMood] = [.idle, .thinking, .working, .alert, .happy, .sad, .resting]
    static let row: CGFloat = 56
    static let page: CGFloat = 124

    @State private var mood = UserDefaults.standard.string(forKey: "TrekBotMood").flatMap(BotMood.init(rawValue:)) ?? .idle
    @State private var dressed = !UserDefaults.standard.bool(forKey: "TrekBotPlain")
    @State private var unread = false
    private let part = UserDefaults.standard.string(forKey: "TrekBotPart")

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 22) {
                    if part == nil {
                        controls
                    }
                    if part != "page" {
                        title("List size")
                        rows
                    }
                    if part != "row" {
                        title("Page size")
                        pages
                    }
                }
                .padding(20)
            }
            .background(PageGround(color: Trek.grouped))
            .navigationTitle("Characters")
            .navigationBarTitleDisplayMode(part == nil ? .automatic : .inline)
        }
    }

    private var controls: some View {
        VStack(spacing: 12) {
            LabeledContent("Mood") {
                Picker("Mood", selection: $mood) {
                    ForEach(Self.moods, id: \.self) { Text($0.rawValue.capitalized).tag($0) }
                }
                .pickerStyle(.menu)
            }
            Toggle("Dressed", isOn: $dressed)
            Toggle("Something new", isOn: $unread)
        }
    }

    private var rows: some View {
        VStack(alignment: .leading, spacing: 14) {
            ForEach(BotCast.all, id: \.self) { who in
                HStack(spacing: 12) {
                    character(who, size: Self.row)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(who.capitalized).foregroundStyle(Trek.foreground)
                        Text(mood.rawValue.capitalized).font(.ui(.footnote)).foregroundStyle(Trek.muted)
                    }
                    Spacer(minLength: 0)
                }
            }
        }
    }

    private var pages: some View {
        LazyVGrid(columns: [GridItem(.adaptive(minimum: Self.page + 24), spacing: 16)], spacing: 20) {
            ForEach(BotCast.all, id: \.self) { who in
                VStack(spacing: 6) {
                    character(who, size: Self.page)
                    Text(who.capitalized).font(.ui(.footnote)).foregroundStyle(Trek.muted)
                }
            }
        }
    }

    private func character(_ who: String, size: CGFloat) -> some View {
        BotFigure(character: who, dressed: dressed, mood: mood, unread: unread ? 1 : 0, size: size,
                  id: "gallery-\(who)-\(Int(size))", label: "\(who.capitalized), \(mood.rawValue)", lively: size == Self.page)
    }

    private func title(_ text: String) -> some View {
        Text(text.uppercased()).font(.ui(.caption).weight(.semibold)).foregroundStyle(Trek.muted)
    }
}
#endif
