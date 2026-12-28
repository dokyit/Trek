import SwiftUI

/// Which of Trek's characters a bot is, as the computer's own form of it has it: the bot as
/// it will stand, the eight under it, and each plain or in its own thing. Another character keeps
/// the outfit of the one before. A picture of the user's own is picked on the computer.
struct BotLookPicker: View {
    /// None: it has a picture of the user's own, or is new and none was picked.
    @Binding var pal: Int?
    /// None: it's a new one.
    var bot: BotRow?
    var link: HostLink
    @Environment(\.horizontalSizeClass) private var sizeClass

    private var look: (character: String, dressed: Bool)? { pal.flatMap(BotCast.of(pal:)) }

    var body: some View {
        VStack(spacing: 14) {
            Group {
                if let look {
                    BotFigure(character: look.character, dressed: look.dressed, size: 96, id: "look", lively: true)
                } else if let bot {
                    BotAvatar(hash: bot.avatar, bot: bot.id, name: bot.name, link: link, size: 88)
                } else {
                    BotOutline(size: 96)
                }
            }
            .background(alignment: .bottom) { if look != nil { BotGround(width: 106) } }
            .frame(maxWidth: .infinity)
            .accessibilityHidden(true)
            // All eight in a line where there's room, else in two.
            LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 4), count: sizeClass == .regular ? 8 : 4), spacing: 4) {
                ForEach(BotCast.all, id: \.self) { character in
                    choice(character, dressed: look?.dressed ?? true, on: look?.character == character) {
                        BotFigure(character: character, dressed: look?.dressed ?? true, size: 52, id: "pick-\(character)")
                            .frame(maxWidth: .infinity)
                            .padding(.vertical, 6)
                    }
                    .accessibilityLabel(character.capitalized)
                }
            }
            if let look {
                HStack(spacing: 4) {
                    ForEach([false, true], id: \.self) { dressed in
                        choice(look.character, dressed: dressed, on: look.dressed == dressed) {
                            HStack(spacing: 6) {
                                BotFigure(character: look.character, dressed: dressed, size: 32, id: "wear-\(dressed)")
                                Text(dressed ? BotCast.wears(look.character) : "Plain")
                                    .font(.ui(.subheadline))
                                    .foregroundStyle(Trek.foreground)
                            }
                            .padding(.leading, 8)
                            .padding(.trailing, 14)
                            .frame(minHeight: 44)
                        }
                    }
                }
            }
        }
    }

    private func choice(_ character: String, dressed: Bool, on: Bool, @ViewBuilder label: () -> some View) -> some View {
        let shape = RoundedRectangle(cornerRadius: Trek.corner(10), style: .continuous)
        return Button { pal = BotCast.pal(character, dressed: dressed) } label: {
            label()
                .overlay { if on { shape.strokeBorder(Trek.foreground, lineWidth: 1.5) } }
                .contentShape(shape)
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(on ? .isSelected : [])
    }
}

/// Where a character will stand and none does yet: Your own.
struct BotOutline: View {
    var size: CGFloat
    /// It's a row to start one from.
    var plus = false

    var body: some View {
        Circle()
            .strokeBorder(Trek.muted.opacity(0.6), style: StrokeStyle(lineWidth: size > 60 ? 1.5 : 1.2, dash: size > 60 ? [6, 5] : [4, 3.5]))
            .padding(size * 0.07)
            .frame(width: size, height: size)
            .overlay { if plus { Image(systemName: "plus").font(.system(size: size * 0.32, weight: .medium)).foregroundStyle(Trek.muted) } }
            .accessibilityHidden(true)
    }
}
