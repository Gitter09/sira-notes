import CoreImage.CIFilterBuiltins
import SwiftUI

struct ReceivingView: View {
    let root: String

    @Environment(\.dismiss) private var dismiss
    @ViewState private var requested = false
    @ViewState private var busy = false
    @ViewState private var session: ReceivingSession?
    @ViewState private var status: ReceivingStatus?
    @ViewState private var error: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            Text("Receive Captures").font(.title2)
            Text("Paired phones can send captures to this Mac while receiving is on. They cannot read your library.")
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)

            if let status, status.running {
                LabeledContent("Receiving at") {
                    Text(verbatim: status.endpoint).textSelection(.enabled)
                }
                if let request = status.request {
                    VStack(alignment: .leading, spacing: 8) {
                        Text("Approve this phone?").font(.headline)
                        Text("Only approve if you just scanned the code on this phone.")
                        LabeledContent("Device", value: request.origin)
                        Text("Certificate fingerprint").foregroundStyle(.secondary)
                        Text(verbatim: request.fingerprint)
                            .font(.system(.caption, design: .monospaced))
                            .textSelection(.enabled)
                        HStack {
                            Button("Decline") { decide(request, approve: false) }
                            Button("Allow Uploads") { decide(request, approve: true) }
                        }
                    }
                } else if let enrollment = status.enrollment {
                    VStack(alignment: .leading, spacing: 8) {
                        Text("Pair a phone").font(.headline)
                        Text("Scan this code in Sira on Android, then approve the request here. The code expires after five minutes; don’t share it.")
                            .fixedSize(horizontal: false, vertical: true)
                        PairingCode(payload: enrollment)
                            .frame(maxWidth: .infinity)
                    }
                }
                if let message = status.message {
                    Text(verbatim: message).foregroundStyle(.secondary)
                }
            } else if busy {
                ProgressView(requested ? "Starting receiver…" : "Stopping receiver…")
            } else {
                Text("Receiving is off.").foregroundStyle(.secondary)
            }

            if let error = error ?? status?.error {
                Label(error, systemImage: "exclamationmark.triangle")
                    .foregroundStyle(.red)
                    .fixedSize(horizontal: false, vertical: true)
            }

            HStack {
                if requested {
                    Button("Stop Receiving") {
                        requested = false
                        status = nil
                    }
                        .disabled(session == nil)
                } else {
                    Button("Start Receiving") {
                        error = nil
                        status = nil
                        busy = true
                        requested = true
                    }
                    .disabled(busy)
                }
                Spacer()
                Button("Done") { dismiss() }
            }
        }
        .padding(24)
        .frame(width: 480)
        .task(id: requested) {
            if requested { await receiveWhileVisible() }
        }
    }

    @MainActor
    private func receiveWhileVisible() async {
        let path = root
        defer {
            requested = false
            busy = false
        }
        do {
            let started = try await Task.detached { try startReceiving(root: path) }.value
            if !Task.isCancelled { session = started }
            while !Task.isCancelled {
                let current = receivingStatus(session: started)
                status = current
                if !current.running { break }
                try? await Task.sleep(for: .milliseconds(250))
            }
            session = nil
            await Task.detached { stopReceiving(session: started) }.value
            if Task.isCancelled { status = nil }
        } catch {
            if !Task.isCancelled { self.error = receivingErrorMessage(error) }
        }
    }

    private func decide(_ request: ReceivingPairingRequest, approve: Bool) {
        guard let session else { return }
        do {
            try decideReceivingPairing(session: session, origin: request.origin, approve: approve)
            error = nil
        } catch {
            self.error = receivingErrorMessage(error)
        }
        status = receivingStatus(session: session)
    }

    private func receivingErrorMessage(_ error: Error) -> String {
        if let failure = error as? ReceivingError, case let .Receiver(message) = failure {
            return message
        }
        return error.localizedDescription
    }
}

private struct PairingCode: View {
    let payload: String
    @ViewState private var image: CGImage?

    var body: some View {
        Group {
            if let image {
                Image(decorative: image, scale: 1)
                    .interpolation(.none)
                    .resizable()
                    .frame(width: 224, height: 224)
                    .padding(16)
                    .background(.white)
                    .accessibilityLabel("Phone pairing QR code")
            } else {
                Text("Could not render the pairing code. Restart receiving to try again.")
                    .foregroundStyle(.secondary)
            }
        }
        .task(id: payload) {
            let filter = CIFilter.qrCodeGenerator()
            filter.message = Data(payload.utf8)
            image = filter.outputImage.flatMap { CIContext().createCGImage($0, from: $0.extent) }
        }
    }
}
