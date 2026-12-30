import CoreImage.CIFilterBuiltins
import CryptoKit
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
            Text("Devices").font(.title2)
            Text("Paired phones can send captures while this window is open and receiving is on. Library access starts off each time.")
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)

            if let status, status.running {
                LabeledContent("Receiving at") {
                    Text(verbatim: status.endpoint).textSelection(.enabled)
                }
                if !status.phones.isEmpty {
                    Divider()
                    Text("Library access").font(.headline)
                    Text("Match the phone ID and fingerprint in Android Sync. Access shares all visible text, conversations and revision history, with attachments on demand. Ending access stops new requests but keeps offline copies.")
                        .fixedSize(horizontal: false, vertical: true)
                    ScrollView {
                        VStack(alignment: .leading, spacing: 14) {
                            ForEach(status.phones, id: \.id) { phone in
                                VStack(alignment: .leading, spacing: 5) {
                                    Text(verbatim: phone.origin)
                                    Text(verbatim: phone.fingerprint)
                                        .font(.system(.caption, design: .monospaced))
                                        .foregroundStyle(.secondary)
                                        .fixedSize(horizontal: false, vertical: true)
                                    Button(phone.reading ? "End Library Access" : "Allow Library Access") {
                                        setAccess(phone)
                                    }
                                    .disabled(!phone.reading && status.phones.contains(where: \.reading))
                                }
                                .textSelection(.enabled)
                            }
                        }.frame(maxWidth: .infinity, alignment: .leading)
                    }.frame(height: status.phones.count == 1 ? 100 : 160)
                }
                if let request = status.request {
                    VStack(alignment: .leading, spacing: 8) {
                        Text("Approve this phone?").font(.headline)
                        Text("Check the phone ID in Android Sync before allowing uploads.")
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
                    if status.phones.isEmpty {
                        enrollmentCode(enrollment)
                    } else {
                        DisclosureGroup("Pair another phone") { enrollmentCode(enrollment) }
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
        .frame(width: 520)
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

    private func enrollmentCode(_ enrollment: String) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("On Android, open Settings → Devices → Scan pairing code. Keep the whole white border in view. The code expires in five minutes. Don’t share it.")
                .fixedSize(horizontal: false, vertical: true)
            PairingCode(payload: enrollment).id(enrollment).frame(maxWidth: .infinity)
        }
    }

    private func setAccess(_ phone: ReceivingPhone) {
        guard let session else { return }
        do {
            try setReceivingAccess(session: session, id: phone.id, allow: !phone.reading)
            error = nil
        } catch { self.error = receivingErrorMessage(error) }
        status = receivingStatus(session: session)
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
    @ViewState private var single = false
    @ViewState private var progress = ""

    var body: some View {
        VStack(spacing: 6) {
            if let image {
                Image(decorative: image, scale: 2)
                    .interpolation(.none)
                    .padding(24)
                    .background(.white)
                    .accessibilityLabel("Phone pairing QR code")
            }
            Text(progress).font(.callout).monospacedDigit()
            Button(single ? "Use rotating codes" : "Use one code for older phones") { single.toggle() }
        }
        .task(id: single) {
            let bytes = Data(payload.utf8)
            let encoded = bytes.base64EncodedString()
            let digest = Data(SHA256.hash(data: bytes)).base64EncodedString()
            let parts = (encoded.utf8.count + 199) / 200
            let context = CIContext()
            var frames: [CGImage] = []
            for index in 0..<(single ? 1 : parts) {
                let filter = CIFilter.qrCodeGenerator()
                let chunk = encoded.dropFirst(index * 200).prefix(200)
                filter.message = single ? bytes : Data("sira1:\(digest):\(index):\(parts):\(chunk)".utf8)
                filter.correctionLevel = single ? "L" : "M"
                guard let code = filter.outputImage else { break }
                let scale = floor((single ? 840 : 640) / code.extent.width)
                let scaled = code.transformed(by: CGAffineTransform(scaleX: scale, y: scale))
                guard let frame = context.createCGImage(scaled, from: scaled.extent) else { break }
                frames.append(frame)
            }
            guard frames.count == (single ? 1 : parts), !frames.isEmpty else {
                image = nil
                progress = "Could not render the code. Restart receiving."
                return
            }
            while !Task.isCancelled {
                for (index, frame) in frames.enumerated() {
                    image = frame
                    progress = single ? "Single code" : "Hold still · Code \(index + 1) of \(parts)"
                    if single { return }
                    do { try await Task.sleep(for: .milliseconds(900)) } catch { return }
                }
            }
        }
    }
}
