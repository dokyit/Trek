import AuthenticationServices
import SwiftUI

/// Settings › This iPhone › ChatGPT: the user's ChatGPT plans in Trek (OpenAI's UI guidelines for
/// plan usage: what the button says, the first-time card, where usage is managed). Each account
/// with how it stands, and the same things to do with it as any other service's. Free in Trek.
struct ChatGPTView: View {
    @Environment(\.webAuthenticationSession) private var web
    private var accounts: ChatGPTAccounts { .shared }
    @State private var renaming: AccountRename.Asked?
    @State private var removing: ChatGPTAccount?

    /// The one new threads use, then the others signed in, then those kept to sign in to again.
    private var listed: [ChatGPTAccount] {
        let active = accounts.active?.id
        let signedIn = accounts.all.filter(\.signedIn)
        return signedIn.filter { $0.id == active } + signedIn.filter { $0.id != active } + accounts.all.filter { !$0.signedIn }
    }

    var body: some View {
        CardList {
            ChatGPTSection()

            ForEach(listed) { a in
                Section { card(a) } header: {
                    if a == listed.first { Text(listed.count > 1 ? "Accounts" : "Account") }
                }
            }

            if accounts.all.contains(where: \.signedIn) {
                Section {
                    Button("Add another account") { signIn(nil) }
                        .disabled(accounts.signingIn)
                        .accessibilityIdentifier("chatgpt-another")
                }
            } else if !accounts.all.isEmpty {
                Section {
                    Button("Use a different account") { signIn(nil) }
                        .disabled(accounts.signingIn)
                        .accessibilityIdentifier("chatgpt-another")
                }
            }
        }
        .scrollContentBackground(.hidden)
        .readableMargins()
        .background(PageGround(color: Trek.grouped))
        .navigationTitle("ChatGPT")
        .navigationBarTitleDisplayMode(.inline)
        .modifier(AccountRename(asked: $renaming) { id, label in
            if let a = accounts.all.first(where: { $0.id == id }) { accounts.rename(a, label) }
        })
        .confirmationDialog(removing.map { "\($0.signedIn ? "Sign out of" : "Remove") “\(accounts.label($0))”?" } ?? "", isPresented: Binding(get: { removing != nil }, set: { if !$0 { removing = nil } }),
                            titleVisibility: .visible, presenting: removing) { a in
            Button(a.signedIn ? "Sign Out" : "Remove", role: .destructive) {
                if a.signedIn { Task { await accounts.signOut(a) } } else { accounts.forget(a) }
            }
            .accessibilityIdentifier("chatgpt-sign-out-confirm")
        } message: { a in
            Text(a.signedIn ? "Its threads stay on this \(ThisDevice.noun). Sign in to it again, or pick another model in them, to carry on."
                 : "It leaves this list. Its threads stay on this \(ThisDevice.noun); pick another model in them to carry on.")
        }
        .onAppear { accounts.reload() }
        .onDisappear { accounts.note = nil }
        .welcomesToChatGPT()
    }

    private func signIn(_ a: ChatGPTAccount?, consent: Bool = false) {
        let web = web
        Task { await accounts.signIn(a, consent: consent, web: web) }
    }

    private func card(_ a: ChatGPTAccount) -> some View {
        let agent = PhoneAgents.chatGPT(a.id)
        let active = a.id == accounts.active?.id
        return AccountCard(title: accounts.label(a), state: state(a), isDefault: active && accounts.all.filter(\.ready).count > 1,
                           week: PhoneTally.week(agent).words, page: a.ready ? ChatGPTEndpoints.usage : nil, pageWords: "Manage usage",
                           fix: !a.signedIn ? "Sign in again" : !a.usesPlan ? "Turn on plan use" : nil, fixing: accounts.signingIn,
                           runFix: { signIn(a, consent: a.signedIn) }) {
            Button("Rename…", symbol: TrekSymbol.rename) {
                renaming = .init(id: a.id, now: AccountLabels.label(ChatGPTAccounts.list(a.id)) ?? "")
            }
            if a.ready, !active { Button("Use for New Threads", symbol: TrekSymbol.newThread) { accounts.use(a) } }
            if a.ready {
                Button("Check Its Models", symbol: TrekSymbol.retry) {
                    accounts.note = nil
                    Task { await accounts.readModels(a) }
                }
                Button("Sign In Again", symbol: TrekSymbol.agents) { signIn(a) }
            }
            Divider()
            Button(a.signedIn ? "Sign Out…" : "Remove…", systemImage: a.signedIn ? "rectangle.portrait.and.arrow.right" : "trash", role: .destructive) { removing = a }
                .accessibilityIdentifier("chatgpt-sign-out")
        }
    }

    private func state(_ a: ChatGPTAccount) -> AccountState {
        if accounts.leaving.contains(a.id) { return .busy("Signing out…") }
        if !a.signedIn { return .off("Not signed in") }
        if !a.usesPlan { return .off("Signed in. Plan use is off") }
        if PhoneAccountBook.shared.out.contains(PhoneAgents.chatGPT(a.id)) { return .limit(resets: nil) }
        if accounts.reading.contains(a.id) { return .busy("Reading its models…") }
        let n = PhoneModelLists.cached(ChatGPTAccounts.list(a.id)).count
        return n > 0 ? .ready("Using your plan · \(n) model\(n == 1 ? "" : "s")") : .unknown("Its models haven't been read yet")
    }
}

/// What the plan does in Trek, and the button that signs in to it while nothing is: first in
/// Settings › This iPhone, and on ChatGPT's own page.
struct ChatGPTSection: View {
    @Environment(\.webAuthenticationSession) private var web
    private var accounts: ChatGPTAccounts { .shared }

    var body: some View {
        let signedIn = accounts.all.contains(where: \.signedIn)
        let last = accounts.last
        Section {
            VStack(alignment: .leading, spacing: 14) {
                if signedIn {
                    HStack(spacing: 14) {
                        AgentGlyph(key: "openai", size: 44)
                        VStack(alignment: .leading, spacing: 4) {
                            Text("ChatGPT").font(.ui(.title3).weight(.semibold)).accessibilityAddTraits(.isHeader)
                            Text("Your ChatGPT plan or credits").font(.ui(.subheadline))
                        }
                        .fixedSize(horizontal: false, vertical: true)
                    }
                } else {
                    HStack(spacing: 12) {
                        AgentGlyph(key: "openai", size: 30)
                        Text("Use your ChatGPT plan").font(.ui(.title3).weight(.semibold))
                    }
                    .accessibilityElement(children: .combine)
                    .accessibilityAddTraits(.isHeader)
                    Text("Run threads on this \(ThisDevice.noun) with the usage included in your ChatGPT plan or credits. There's no key to copy.")
                        .font(.ui(.subheadline)).foregroundStyle(Trek.muted)
                        .fixedSize(horizontal: false, vertical: true)
                    ContinueWithChatGPT(busy: accounts.signingIn) {
                        let web = web
                        Task { await accounts.signIn(last, web: web) }
                    }
                    if let last {
                        Text("Signs in to \(accounts.label(last)) again.")
                            .font(.ui(.footnote)).foregroundStyle(Trek.muted)
                    }
                }
                if let note = accounts.note {
                    Label(note, symbol: TrekSymbol.warning)
                        .font(.ui(.footnote)).foregroundStyle(Trek.failed)
                        .fixedSize(horizontal: false, vertical: true)
                        .accessibilityIdentifier("chatgpt-note")
                }
            }
            .padding(.vertical, 6)
            .alignmentGuide(.listRowSeparatorLeading) { $0[.leading] }
        } footer: {
            if !signedIn {
                Text("\(PlusFeature.chatGPTSplit)\n\nYour sign-in stays in this \(ThisDevice.noun)'s Keychain.")
                    .font(.ui(.footnote))
            }
        }
    }
}

/// OpenAI's button for starting the sign-in: its words, its mark, black on light and white on
/// dark, at the proportions of its brand sheet (45 high, a 21-point mark, 12-point corners).
struct ContinueWithChatGPT: View {
    var busy = false
    var action: () -> Void

    var body: some View {
        ServiceSignInButton(glyph: "glyph-openai", words: "Continue with ChatGPT", busy: busy, action: action)
            .accessibilityIdentifier("continue-with-chatgpt")
    }
}

/// The button that opens a service's own sign-in page: its mark and its name.
struct ServiceSignInButton: View {
    var glyph: String
    var words: String
    var busy = false
    var action: () -> Void
    @Environment(\.colorScheme) private var scheme
    @ScaledMetric(relativeTo: .body) private var mark: CGFloat = 21

    private var ink: Color { scheme == .dark ? .black : .white }

    var body: some View {
        Button(action: action) {
            HStack(spacing: 10) {
                if busy {
                    ProgressView().tint(ink).frame(width: mark, height: mark)
                } else {
                    Image(glyph).renderingMode(.template).resizable().scaledToFit().frame(width: mark, height: mark)
                }
                Text(words).font(.ui(.body).weight(.semibold))
            }
            .foregroundStyle(ink)
            .padding(.horizontal, 18)
            .padding(.vertical, 11)
            .frame(maxWidth: 340, minHeight: 45)
            .background(scheme == .dark ? Color.white : .black, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .disabled(busy)
    }
}

/// "Using ChatGPT plan", with where its usage is managed: beside the model menu and the composer
/// of a thread that runs on it. At the limit it says so, and Manage usage is what to do.
struct ChatGPTPlanRow: View {
    /// Over the composer: smaller, on its own plate only at the limit.
    var compact = false
    /// The account it's about (its agent's key); nil: the one new threads use.
    var agent: String?
    /// Says which account, where there are several.
    var naming = true

    private var account: ChatGPTAccount? {
        let accounts = ChatGPTAccounts.shared
        return agent.flatMap(accounts.account(of:)) ?? accounts.active
    }
    private var limited: Bool { account.map { PhoneAccountBook.shared.out.contains(PhoneAgents.chatGPT($0.id)) } ?? false }
    private var words: String {
        if limited { return "Usage limit reached" }
        let accounts = ChatGPTAccounts.shared
        guard naming, let account, accounts.all.filter(\.signedIn).count > 1 else { return "Using ChatGPT plan" }
        return "Using ChatGPT plan · \(accounts.label(account))"
    }

    var body: some View {
        BesideOrOver(spacing: 8) {
            HStack(spacing: 7) {
                Image("glyph-openai").renderingMode(.template).resizable().scaledToFit()
                    .frame(width: 15, height: 15).accessibilityHidden(true)
                Text(words)
                    .fontWeight(limited ? .semibold : .medium)
                    .lineLimit(2)
                    .truncationMode(.middle)
            }
            if !compact || limited { Spacer(minLength: 4) }
            Link("Manage usage", destination: ChatGPTEndpoints.usage)
                .fontWeight(.semibold)
                .foregroundStyle(limited ? Trek.background : Trek.accent)
                .padding(.horizontal, limited ? 12 : 0)
                .padding(.vertical, limited ? 6 : 0)
                .background { if limited { Capsule().fill(Trek.foreground) } }
        }
        .font(.ui(compact ? .footnote : .subheadline))
        .foregroundStyle(limited ? Trek.foreground : Trek.muted)
        .padding(compact && limited ? 10 : 0)
        .background { if compact && limited { RoundedRectangle(cornerRadius: Trek.corner(.card), style: .continuous).fill(Trek.foreground.opacity(0.06)) } }
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("chatgpt-plan")
    }
}

/// Once, after the first sign-in with plan use on.
private struct ChatGPTWelcome: View {
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        ScrollView {
            VStack(spacing: 16) {
                AgentGlyph(key: "openai", size: 56).padding(.top, 28)
                Text("You're using your ChatGPT plan")
                    .font(.ui(.title3).weight(.semibold)).multilineTextAlignment(.center)
                    .accessibilityAddTraits(.isHeader)
                Text("ChatGPT threads on this \(ThisDevice.noun) use the usage included in your plan or credits. You can see it, and give Trek a limit, in ChatGPT's settings.")
                    .font(.ui(.body)).foregroundStyle(Trek.muted).multilineTextAlignment(.center)
                    .fixedSize(horizontal: false, vertical: true)
                Button { dismiss() } label: {
                    Text("Got it").font(.ui(.body).weight(.semibold)).frame(maxWidth: .infinity).padding(.vertical, 6)
                }
                .buttonStyle(.borderedProminent)
                .tint(Trek.foreground)
                .foregroundStyle(Trek.background)
                .padding(.top, 8)
                .accessibilityIdentifier("chatgpt-got-it")
                Link("Manage usage", destination: ChatGPTEndpoints.usage).font(.ui(.subheadline))
            }
            .padding(24)
            .frame(maxWidth: 480)
            .frame(maxWidth: .infinity)
        }
        .scrollBounceBehavior(.basedOnSize)
        .presentationDetents([.medium, .large])
    }
}

extension View {
    /// Shows the welcome once, over this page while it's the one on top.
    func welcomesToChatGPT() -> some View { modifier(WelcomesToChatGPT()) }
}

private struct WelcomesToChatGPT: ViewModifier {
    /// A page under another in the same stack leaves it to that one.
    @State private var onTop = false
    private var accounts: ChatGPTAccounts { .shared }

    func body(content: Content) -> some View {
        content
            .onAppear { onTop = true }
            .onDisappear { onTop = false }
            .sheet(isPresented: Binding(get: { onTop && accounts.welcoming }, set: { if !$0 { accounts.welcoming = false } })) {
                ChatGPTWelcome()
            }
    }
}
