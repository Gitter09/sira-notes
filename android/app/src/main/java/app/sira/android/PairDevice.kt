package app.sira.android

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.AtomicFile
import org.json.JSONException
import org.json.JSONObject
import java.io.File
import java.io.FileNotFoundException
import java.io.IOException
import java.security.GeneralSecurityException
import java.security.KeyPairGenerator
import java.security.KeyStore
import java.security.MessageDigest
import java.security.cert.CertificateException
import java.security.cert.CertificateFactory
import java.security.cert.X509Certificate
import java.security.spec.ECGenParameterSpec
import java.util.Base64
import java.util.UUID

data class Peer(
    val endpoint: String, val libraryId: String, val pin: String, val alias: String,
    val certificate: String? = null,
)

internal fun receiverCertificate(encoded: String, pin: String): X509Certificate {
    require(encoded.length in 1..8192 && transferDigest.matches(pin))
    val der = Base64.getDecoder().decode(encoded)
    val expected = pin.chunked(2).map { it.toInt(16).toByte() }.toByteArray()
    require(MessageDigest.isEqual(expected, MessageDigest.getInstance("SHA-256").digest(der)))
    val leaf = try {
        CertificateFactory.getInstance("X.509").generateCertificate(der.inputStream()) as X509Certificate
    } catch (error: CertificateException) {
        throw IllegalArgumentException("Invalid receiver certificate", error)
    }
    require(leaf.encoded.contentEquals(der) && leaf.basicConstraints == -1)
    return leaf
}

// Preview and pairing accept the same local receiver format. Never open a scanned URL.
private fun enrollmentDetails(text: String): JSONObject {
    val details = JSONObject(text)
    receiverCertificate(details.getString("certificate"), details.getString("pin"))
    require(details.getString("token").isNotBlank())
    UUID.fromString(details.getString("library_id"))
    receiverEndpoint(details.getString("endpoint"))
    return details
}

internal fun enrollmentAddress(text: String): String? = try {
    receiverEndpoint(enrollmentDetails(text).getString("endpoint"))
} catch (_: JSONException) {
    null
} catch (_: IllegalArgumentException) {
    null
}

object PairDevice {
    @Synchronized
    fun pair(context: Context, enrollment: String, origin: String): Peer {
        val details = try {
            enrollmentDetails(enrollment)
        } catch (_: JSONException) {
            throw IllegalArgumentException("Invalid enrollment JSON")
        }
        val peer = Peer(
            receiverEndpoint(details.getString("endpoint")),
            details.getString("library_id"),
            details.getString("pin"),
            "learning-transfer-${UUID.randomUUID()}",
            details.getString("certificate"),
        )
        val token = details.getString("token")
        require(origin.isNotBlank())
        val previous = load(context)
        try {
            KeyPairGenerator.getInstance(KeyProperties.KEY_ALGORITHM_EC, "AndroidKeyStore").apply {
                initialize(
                    KeyGenParameterSpec.Builder(peer.alias, KeyProperties.PURPOSE_SIGN)
                        .setAlgorithmParameterSpec(ECGenParameterSpec("secp256r1"))
                        // Conscrypt signs the already-hashed TLS transcript with NONEwithECDSA.
                        .setDigests(KeyProperties.DIGEST_SHA256, KeyProperties.DIGEST_NONE)
                        .build(),
                )
                generateKeyPair()
            }
            val reply = TransferClient.enroll(peer, JSONObject()
                .put("origin_device", origin)
                .put("library_id", peer.libraryId)
                .put("token", token)
                .toString())
            if (reply.optString("library_id") != peer.libraryId || reply.optString("origin_device") != origin) {
                throw IOException("Receiver acknowledged a different pairing")
            }
            LibraryMirror.wipe(context)
            save(context, peer)
        } catch (error: Exception) {
            try {
                transferKeyStore().deleteEntry(peer.alias)
            } catch (cleanup: GeneralSecurityException) {
                error.addSuppressed(cleanup)
            } catch (cleanup: IOException) {
                error.addSuppressed(cleanup)
            }
            throw error
        }
        if (previous != null) transferKeyStore().deleteEntry(previous.alias)
        return peer
    }

    @Synchronized
    fun load(context: Context): Peer? {
        val bytes = try {
            pairingFile(context).readFully()
        } catch (_: FileNotFoundException) {
            return null
        }
        val saved = JSONObject(bytes.toString(Charsets.UTF_8))
        return Peer(saved.getString("endpoint"), saved.getString("library_id"),
            saved.getString("pin"), saved.getString("alias"), saved.optString("certificate").ifEmpty { null })
    }

    // A legacy pairing already authenticates the Mac. Never replace its key, grants or mirror.
    @Synchronized
    fun upgrade(context: Context, previous: Peer, enrollment: String): Peer {
        require(previous.certificate == null && load(context) == previous)
        val details = enrollmentDetails(enrollment)
        require(details.getString("library_id") == previous.libraryId && details.getString("pin") == previous.pin)
        val updated = previous.copy(certificate = details.getString("certificate"))
        save(context, updated)
        return updated
    }

    @Synchronized
    fun forget(context: Context) {
        val peer = load(context)
        LibraryMirror.wipe(context)
        if (peer != null) transferKeyStore().deleteEntry(peer.alias)
        pairingFile(context).delete()
        TransferWorker.invalidate()
    }

    @Synchronized
    fun changeEndpoint(context: Context, endpoint: String) {
        val peer = load(context) ?: throw IllegalStateException("No paired receiver")
        save(context, peer.copy(endpoint = receiverEndpoint(endpoint)))
    }

    private fun pairingFile(context: Context) = AtomicFile(File(context.noBackupFilesDir, "transfer-peer.json"))

    private fun save(context: Context, peer: Peer) {
        val data = JSONObject().put("endpoint", peer.endpoint).put("library_id", peer.libraryId)
            .put("pin", peer.pin).put("alias", peer.alias).put("certificate", peer.certificate)
            .toString().toByteArray(Charsets.UTF_8)
        val file = pairingFile(context)
        val output = file.startWrite()
        try {
            output.write(data)
            file.finishWrite(output)
            check(file.readFully().contentEquals(data)) { "Could not store pairing" }
            TransferWorker.invalidate()
        } catch (error: IOException) {
            file.failWrite(output)
            throw error
        }
    }
}

internal fun transferKeyStore(): KeyStore = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }

internal val transferDigest = Regex("[0-9a-f]{64}")
private val endpointPattern = Regex("https://((?:0|[1-9][0-9]{0,2})(?:\\.(?:0|[1-9][0-9]{0,2})){3}):([1-9][0-9]{0,4})/?")

internal fun receiverEndpoint(value: String): String {
    val match = requireNotNull(endpointPattern.matchEntire(value.trim())) { "Use https://IPv4:port" }
    val (host, port) = match.destructured
    require(host.split('.').all { it.toInt() <= 255 } && port.toInt() <= 65535) { "Invalid receiver address" }
    return "https://$host:$port"
}
