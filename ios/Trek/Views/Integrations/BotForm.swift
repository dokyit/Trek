import SwiftUI

// The parts New bot, a bot’s Edit page and Clone a project share: a labelled card of the form, when it runs, and
// the text fields.

/// A heading over a card of a bot's form.
struct BotFormPart<Content: View>: View {
    var title: String
    /// Said under the card.
    var note: String? = nil
    @ViewBuilder var content: Content

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            BotPageHeading(title)
            BotCard { content }
            if let note {
                Text(note)
                    .font(.ui(.footnote))
                    .foregroundStyle(Trek.muted)
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(.horizontal, 16)
                    .padding(.top, 4)
            }
        }
    }
}

/// A line of a form's card: what it's about, and its control.
struct BotFormLine<Value: View>: View {
    var name: String
    @ViewBuilder var value: Value

    init(_ name: String, @ViewBuilder value: () -> Value) {
        self.name = name
        self.value = value()
    }

    /// `name` is the computer's own words.
    init(verbatim name: String, @ViewBuilder value: () -> Value) { self.init(name, value: value) }

    var body: some View {
        HStack {
            Text(name).foregroundStyle(Trek.foreground)
            Spacer(minLength: 8)
            value
        }
        .padding(.leading, 16)
        .padding(.trailing, 4)
        .frame(minHeight: 48)
    }
}

/// When it runs by itself, picked, and what to do each time.
struct BotRunsFields: View {
    @Binding var runs: BotRuns
    /// Nil: its words are too long to change here.
    var routine: Binding<String>?

    var body: some View {
        VStack(spacing: 0) {
            Picker("Runs", selection: $runs.kind) {
                ForEach(BotRuns.Kind.allCases) { Text($0.title).tag($0) }
            }
            .pickerStyle(.menu)
            .tint(Trek.foreground)
            .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
            .padding(.horizontal, 4)
            if runs.kind == .weekly {
                Divider().overlay(Trek.border)
                BotFormLine("On") {
                    Picker("Day", selection: $runs.day) {
                        ForEach(BotRuns.days.indices, id: \.self) { Text(BotRuns.days[$0].capitalized).tag($0) }
                    }
                    .pickerStyle(.menu)
                    .tint(Trek.foreground)
                }
            }
            if runs.kind.timed {
                Divider().overlay(Trek.border)
                DatePicker("At", selection: time, displayedComponents: .hourAndMinute)
                    .padding(.horizontal, 16)
                    .frame(minHeight: 48)
            }
            if runs.kind == .hours {
                Divider().overlay(Trek.border)
                Stepper(runs.every == 1 ? "Every hour" : "Every \(runs.every) hours", value: $runs.every, in: 1...24)
                    .padding(.horizontal, 16)
                    .frame(minHeight: 48)
            }
            if runs.kind != .asked, let routine {
                Divider().overlay(Trek.border)
                TextField("What to do when it runs", text: routine, axis: .vertical)
                    .lineLimit(2...6)
                    .padding(14)
            }
        }
        .font(.ui(.subheadline))
    }

    /// The time of day as a date, for the system's time picker.
    private var time: Binding<Date> {
        Binding {
            Calendar.current.date(bySettingHour: runs.hour, minute: runs.minute, second: 0, of: .now) ?? .now
        } set: { picked in
            let parts = Calendar.current.dateComponents([.hour, .minute], from: picked)
            (runs.hour, runs.minute) = (parts.hour ?? 9, parts.minute ?? 0)
        }
    }
}

/// Why the computer said no, under the button that asked.
struct BotFormError: View {
    var text: String

    var body: some View {
        Label(text, symbol: TrekSymbol.alert)
            .font(.ui(.footnote))
            .foregroundStyle(Trek.failed)
            .fixedSize(horizontal: false, vertical: true)
    }
}
