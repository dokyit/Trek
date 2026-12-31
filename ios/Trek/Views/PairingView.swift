import AVFoundation
import SwiftUI
import VisionKit

/// First run: pair with Trek on a Mac (scan its QR code, or type the address and code), or look
/// around in demo mode.
struct PairingView: View {
    @Environment(AppModel.self) private var model
    @State private var scanning = false
    @State private var manual = false

    var body: some View {
        ZStack {
            ScrollView {
                VStack(spacing: 28) {
                    VStack(spacing: 14) {
                        Image("TrekMark")
                            .resizable()
                            .scaledToFit()
                            .frame(width: 72, height: 72)
                            .shadow(color: Color(hex: 0xFF7A3D).opacity(0.5), radius: 24)
                            // The word beside it says it.
                            .accessibilityHidden(true)
                        Text("Trek")
                            .font(.ui(size: 40, weight: .bold))
                            .tracking(-0.8)
                        Text("Every agent. One trail.\nKeep your agents moving from anywhere.")
                            .multilineTextAlignment(.center)
                            .font(.ui(.body))
                            .foregroundStyle(Trek.muted)
                    }
                    .padding(.top, 70)

                    steps

                    VStack(spacing: 12) {
                        Button {
                            scanning = true
                        } label: {
                            Label("Scan pairing code", systemImage: "qrcode.viewfinder")
                                .font(.ui(.body).weight(.semibold))
                                .foregroundStyle(Trek.background)
                                .frame(maxWidth: .infinity)
                        }
                        .buttonStyle(.contentProminent)
                        .tint(Trek.foreground)
                        .controlSize(.extraLarge)

                        if let error = model.pairingError {
                            PairingFailure(error: error)
                        }

                        if manual {
                            ManualPairForm().transition(.opacity.combined(with: .move(edge: .top)))
                        } else {
                            Button {
                                withAnimation(.snappy) { manual = true }
                            } label: {
                                Text("Enter address and code").frame(maxWidth: .infinity)
                            }
                            .buttonStyle(.content)
                            .controlSize(.extraLarge)
                        }

                        Button("Explore the demo") { model.startDemo() }
                            .font(.ui(.subheadline).weight(.medium))
                            .foregroundStyle(Trek.muted)
                            .padding(.top, 6)
                    }
                    .padding(.horizontal, 24)
                }
                .padding(.bottom, 40)
            }
            .scrollBounceBehavior(.basedOnSize)
            .background { RidgeBackdrop(height: 560, always: true) }

            if model.pairing { PairingProgress() }
        }
        .sheet(isPresented: $scanning) {
            ScannerSheet { link in
                scanning = false
                // Same confirmation as a deep link: name, address and fingerprint first.
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) { model.offer(link) }
            }
        }
    }

    private var steps: some View {
        VStack(alignment: .leading, spacing: 14) {
            // The Mac's page is "Phone & Machines" (settings_view/mobile.rs); "Phone" alone isn't there.
            step(1, "Open Trek on your Mac", "Settings › Phone & Machines, then turn on Let your phone connect")
            step(2, "Scan the code it shows", "Same Wi-Fi, or anywhere over Tailscale")
            step(3, "Approve, steer and start work", "Agents keep running on the Mac")
        }
        .padding(18)
        .frame(maxWidth: .infinity, alignment: .leading)
        .contentCard(radius: .panel)
        .padding(.horizontal, 24)
    }

    private func step(_ n: Int, _ title: String, _ detail: String) -> some View {
        HStack(alignment: .top, spacing: 12) {
            Text("\(n)")
                .font(.ui(.footnote).weight(.bold).monospacedDigit())
                .foregroundStyle(Trek.accent)
                .frame(width: 24, height: 24)
                .background(Trek.accent.opacity(0.14), in: Circle())
            VStack(alignment: .leading, spacing: 2) {
                Text(title).font(.ui(.subheadline).weight(.semibold))
                Text(detail).font(.ui(.footnote)).foregroundStyle(Trek.muted)
            }
        }
    }
}

/// "Pairing…" over the screen while the Mac is asked, with Cancel: it never waits longer than
/// `TrekClient.pairDeadline`, and the user needn't wait that long.
struct PairingProgress: View {
    /// Before the pairing is called off (the scanner sheet stays open on a cancel).
    var cancelling: () -> Void = {}
    @Environment(AppModel.self) private var model

    var body: some View {
        ZStack {
            Color.black.opacity(0.2).ignoresSafeArea()
            VStack(spacing: 14) {
                ProgressView("Pairing…")
                Button("Cancel") {
                    cancelling()
                    model.cancelPairing()
                }
                    .font(.ui(.subheadline).weight(.semibold))
                    .buttonStyle(.content)
            }
            .padding(24)
            .glassEffect(.regular, in: RoundedRectangle(cornerRadius: Trek.corner(.panel)))
        }
    }
}

/// Why the last pairing failed, with Try again (the same Mac, address and code).
struct PairingFailure: View {
    var error: String
    @Environment(AppModel.self) private var model

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Label(error, symbol: TrekSymbol.alert)
                .font(.ui(.footnote))
                .foregroundStyle(Trek.failed)
                .multilineTextAlignment(.leading)
                .frame(maxWidth: .infinity, alignment: .leading)
            if error == AppModel.pairingNeedsPlus, !model.mayPair(hostId: model.lastPairing?.hostId) {
                // Not a failure to retry: a second computer is Trek Plus (once it's there, Try again).
                Button("See Trek Plus") { model.askForPlus(.moreComputers) }
                    .font(.ui(.subheadline).weight(.semibold))
                    .buttonStyle(.content)
            } else if model.lastPairing != nil {
                Button("Try again") { model.retryPairing() }
                    .font(.ui(.subheadline).weight(.semibold))
                    .buttonStyle(.content)
            }
        }
    }
}

extension PairingView {
    static let plainWarning = "Without a fingerprint this \(ThisDevice.noun) can't check that it's really talking to your Mac, and everything you send and see, approvals included, crosses the network unencrypted. Only continue for an older Trek on a network you trust."
}

/// The address, pairing code and fingerprint a Mac shows beside its QR code, for a phone that
/// can't scan it.
struct ManualPairForm: View {
    /// Says why a pairing failed under the form (the scanner's sheet has no other place for it).
    var showsError = false
    @Environment(AppModel.self) private var model
    @State private var address = ""
    @State private var code = ""
    @State private var fingerprint = ""
    @State private var confirmPlain = false

    var body: some View {
        VStack(spacing: 10) {
            if showsError, let error = model.pairingError {
                PairingFailure(error: error)
                Divider()
            }
            TextField("Mac address, e.g. 192.168.1.20:7420", text: $address)
                .textContentType(.URL)
                .keyboardType(.URL)
                .textInputAutocapitalization(.never)
                .autocorrectionDisabled()
            Divider()
            TextField("Pairing code, e.g. K7Q2-9XMV", text: $code)
                .textInputAutocapitalization(.characters)
                .autocorrectionDisabled()
                .font(.code(.body))
            Divider()
            HStack(spacing: 8) {
                // The example is in the hint under it: in the code font it didn't fit the field
                // and ended in "…".
                TextField("Fingerprint", text: $fingerprint)
                    .textInputAutocapitalization(.characters)
                    .autocorrectionDisabled()
                    .font(.code(.body))
                Image(symbol: TrekSymbol.supervised).font(.ui(.footnote)).foregroundStyle(Trek.muted)
            }
            Text(fingerprintHint)
                .font(.ui(.footnote))
                .foregroundStyle(fingerprintInvalid ? Trek.failed : Trek.muted)
                .frame(maxWidth: .infinity, alignment: .leading)
            Button {
                if let prefix = Fingerprint.typedPrefix(fingerprint) {
                    pairTyped(.tls(.prefix(prefix)))
                } else {
                    confirmPlain = true
                }
            } label: {
                // The theme's ink on the foreground tint, as "Scan pairing code" has: iOS's own
                // white label vanished on Night's near-white button.
                Text("Pair").fontWeight(.semibold).foregroundStyle(canPair ? Trek.background : Trek.muted)
                    .frame(maxWidth: .infinity)
            }
            .buttonStyle(.contentProminent)
            .tint(Trek.foreground)
            .controlSize(.large)
            .disabled(!canPair)
            .padding(.top, 4)
        }
        .padding(16)
        .contentCard(radius: .panel)
        .alert("Unencrypted connection", isPresented: $confirmPlain) {
            Button("Connect without encryption", role: .destructive) { pairTyped(.plain) }
            Button("Cancel", role: .cancel) {}
        } message: {
            Text(PairingView.plainWarning)
        }
    }

    private var canPair: Bool {
        !address.trimmingCharacters(in: .whitespaces).isEmpty && code.count >= 8 && !fingerprintInvalid
    }

    private var fingerprintInvalid: Bool {
        !fingerprint.trimmingCharacters(in: .whitespaces).isEmpty && Fingerprint.typedPrefix(fingerprint) == nil
    }

    private var fingerprintHint: String {
        fingerprintInvalid ? "\(Fingerprint.typedLength) characters, 0–9 and A–F, as your Mac shows it."
            : "Shown beside the code on your Mac, like ABCD-1234-EF56-7890. It proves this is your Mac."
    }

    private func pairTyped(_ transport: Transport) {
        var addr = address.trimmingCharacters(in: .whitespaces)
        if !addr.contains(":") { addr += ":7420" }
        model.pair(address: addr, code: code.trimmingCharacters(in: .whitespaces), transport: transport)
    }
}

/// "Pair with Sam's MacBook Pro?": a pairing link (deep link or QR code) never pairs on its
/// own. The user sees which Mac, where, and its fingerprint (to compare with the Mac's screen)
/// and confirms; a link without a fingerprint gets the "Unencrypted connection" warning instead.
struct PairingConfirmSheet: View {
    var link: PairingLink
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    @State private var height: CGFloat = 440

    private var macName: String { link.name ?? "this Mac" }

    var body: some View {
        VStack(spacing: 18) {
            Image(systemName: "laptopcomputer.and.iphone")
                .font(.system(size: 34, weight: .medium))
                .foregroundStyle(Trek.foreground)
                .padding(.top, 30)
            VStack(spacing: 6) {
                Text("Pair with \(macName)?")
                    .font(.ui(.title3).weight(.semibold))
                    .multilineTextAlignment(.center)
                Text(link.address)
                    .font(.code(.subheadline))
                    .foregroundStyle(Trek.muted)
            }

            if let fp = link.fingerprint {
                VStack(spacing: 6) {
                    HStack(spacing: 8) {
                        Image(symbol: TrekSymbol.supervised).font(.ui(.subheadline)).foregroundStyle(Trek.done)
                        Text(Fingerprint.short(fp))
                            .font(.code(.title2).weight(.semibold))
                            .tracking(1)
                    }
                    Text("Check that your Mac shows this fingerprint beside the code.")
                        .font(.ui(.footnote))
                        .foregroundStyle(Trek.muted)
                        .multilineTextAlignment(.center)
                }
                .padding(14)
                .frame(maxWidth: .infinity)
                .background(Trek.foreground.opacity(0.05), in: RoundedRectangle(cornerRadius: Trek.corner(.card), style: .continuous))
            } else {
                VStack(alignment: .leading, spacing: 6) {
                    Label("Unencrypted connection", symbol: TrekSymbol.fullAccess)
                        .font(.ui(.subheadline).weight(.semibold))
                        .foregroundStyle(Trek.caution)
                    Text(PairingView.plainWarning)
                        .font(.ui(.footnote))
                        .foregroundStyle(Trek.foreground.opacity(0.8))
                        .fixedSize(horizontal: false, vertical: true)
                }
                .padding(14)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(Trek.foreground.opacity(0.05), in: RoundedRectangle(cornerRadius: Trek.corner(.card), style: .continuous))
                .overlay(RoundedRectangle(cornerRadius: Trek.corner(.card), style: .continuous).strokeBorder(Trek.foreground.opacity(0.25), lineWidth: 1))
            }

            VStack(spacing: 10) {
                if link.fingerprint != nil {
                    Button {
                        model.pair(address: link.address, alternates: link.alternates, code: link.code, transport: link.transport, hostId: link.hostId)
                    } label: {
                        Text("Pair").fontWeight(.semibold).foregroundStyle(Trek.onEmber).frame(maxWidth: .infinity)
                    }
                    .buttonStyle(.contentProminent)
                    .tint(Trek.ember)
                    .controlSize(.extraLarge)
                } else {
                    Button {
                        model.pair(address: link.address, alternates: link.alternates, code: link.code, transport: .plain, hostId: link.hostId)
                    } label: {
                        Text("Pair without encryption").fontWeight(.medium).foregroundStyle(Trek.caution).frame(maxWidth: .infinity)
                    }
                    .buttonStyle(.content)
                    .controlSize(.extraLarge)
                }
                Button {
                    dismiss()
                } label: {
                    Text("Cancel").frame(maxWidth: .infinity)
                }
                .buttonStyle(.content)
                .controlSize(.extraLarge)
            }
            .padding(.top, 8)
        }
        .padding(.horizontal, 24)
        .padding(.bottom, 12)
        .fixedSize(horizontal: false, vertical: true)
        .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { height = $0 }
        .frame(maxHeight: .infinity, alignment: .top)
        .presentationDetents([.height(height)])
        .presentationDragIndicator(.visible)
        .presentationBackground { PageGround() }
    }
}


/// The camera, looking for a `trek://pair` QR code. Without one (or without leave to use it) the
/// address and code can be typed here; `again`: the machine being paired again.
struct ScannerSheet: View {
    var again: HostLink? = nil
    var found: (PairingLink) -> Void
    @Environment(\.dismiss) private var dismiss
    @Environment(\.openURL) private var openURL
    @Environment(AppModel.self) private var model
    @State private var typing = false
    /// A code that isn't Trek's was seen: said under the viewfinder for a few seconds.
    @State private var notTrek = false
    @State private var notTrekTask: Task<Void, Never>?
    /// The pairing under way was called off: the sheet stays.
    @State private var cancelled = false

    private var cameraAvailable: Bool { DataScannerViewController.isSupported && DataScannerViewController.isAvailable }
    /// The camera is there but this iPhone's owner has turned Trek's access off.
    private var cameraOff: Bool {
        let status = AVCaptureDevice.authorizationStatus(for: .video)
        return status == .denied || status == .restricted
    }

    var body: some View {
        NavigationStack {
            Group {
                if typing {
                    ScrollView {
                        ManualPairForm(showsError: true)
                            .padding(16)
                    }
                    .scrollDismissesKeyboard(.interactively)
                    .background(Trek.background)
                } else if cameraAvailable {
                    QRScanner(found: found, unrecognized: sawOtherCode)
                        .ignoresSafeArea()
                        .overlay(alignment: .bottom) { scannerFoot }
                } else {
                    ContentUnavailableView {
                        Label(cameraOff ? "Camera access is off" : "No camera here", systemImage: "camera.metering.unknown")
                    } description: {
                        Text(cameraOff
                             ? "Trek needs the camera to scan the code your Mac shows. Turn it on in Settings › Apps › Trek, or enter the address and code instead."
                             : "Scanning needs a camera. Enter the address and code your Mac shows instead.")
                    } actions: {
                        Button("Enter address and code") { withAnimation(.snappy) { typing = true } }
                            .buttonStyle(.contentProminent)
                            .tint(Trek.foreground)
                        if cameraOff, let url = URL(string: UIApplication.openSettingsURLString) {
                            Button("Open Settings") { openURL(url) }.buttonStyle(.content)
                        }
                    }
                }
            }
            .navigationTitle(typing ? "Enter address and code" : again.map { "Pair \($0.name) again" } ?? "Scan pairing code")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .topBarLeading) {
                    Button { dismiss() } label: { Image(systemName: "xmark") }
                        .accessibilityLabel("Close")
                }
                .plainInBar()
                if typing, cameraAvailable {
                    ToolbarItem(placement: .topBarTrailing) {
                        Button("Scan") { withAnimation(.snappy) { typing = false } }
                    }
                    .plainInBar()
                }
            }
        }
        .overlay {
            if model.pairing { PairingProgress { cancelled = true } }
        }
        // A second computer typed in by hand, without Trek Plus: the paywall comes up over the scanner.
        .showsPaywall()
        // A typed pairing that went through closes the sheet; one that failed, or was called
        // off, keeps it (with why).
        .onChange(of: model.pairing) { was, now in
            if was, !now, model.pairingError == nil, !cancelled { dismiss() }
            if now { cancelled = false }
        }
        .onDisappear { notTrekTask?.cancel() }
    }

    /// Under the viewfinder: what a code that isn't Trek's means, and the way to type instead.
    private var scannerFoot: some View {
        VStack(spacing: 10) {
            if notTrek {
                Text("That isn't a Trek pairing code. On your Mac, open Settings › Phone & Machines and show the code for Trek on iPhone.")
                    .font(.ui(.footnote).weight(.medium))
                    .multilineTextAlignment(.center)
                    .padding(12)
                    .glassEffect(.regular, in: RoundedRectangle(cornerRadius: Trek.corner(.card), style: .continuous))
                    .transition(.opacity)
            }
            Button("Enter address and code") { withAnimation(.snappy) { typing = true } }
                .font(.ui(.subheadline).weight(.semibold))
                .buttonStyle(.glass)
                .controlSize(.large)
        }
        .padding(.horizontal, 24)
        .padding(.bottom, 24)
    }

    private func sawOtherCode() {
        withAnimation(.snappy) { notTrek = true }
        notTrekTask?.cancel()
        notTrekTask = Task {
            try? await Task.sleep(for: .seconds(5))
            if !Task.isCancelled { withAnimation(.snappy) { notTrek = false } }
        }
    }
}

private struct QRScanner: UIViewControllerRepresentable {
    var found: (PairingLink) -> Void
    var unrecognized: () -> Void

    func makeUIViewController(context: Context) -> DataScannerViewController {
        let vc = DataScannerViewController(recognizedDataTypes: [.barcode(symbologies: [.qr])], qualityLevel: .balanced,
                                           isHighlightingEnabled: true)
        vc.delegate = context.coordinator
        try? vc.startScanning()
        return vc
    }

    func updateUIViewController(_ vc: DataScannerViewController, context: Context) {}

    func makeCoordinator() -> Coordinator { Coordinator(found: found, unrecognized: unrecognized) }

    final class Coordinator: NSObject, DataScannerViewControllerDelegate {
        var found: (PairingLink) -> Void
        var unrecognized: () -> Void
        var done = false

        init(found: @escaping (PairingLink) -> Void, unrecognized: @escaping () -> Void) {
            self.found = found
            self.unrecognized = unrecognized
        }

        func dataScanner(_ scanner: DataScannerViewController, didAdd items: [RecognizedItem], allItems: [RecognizedItem]) {
            for item in items {
                guard case .barcode(let code) = item, let s = code.payloadStringValue, !done else { continue }
                if let link = PairingLink(s) {
                    done = true
                    scanner.stopScanning()
                    found(link)
                } else {
                    unrecognized()
                }
            }
        }
    }
}
