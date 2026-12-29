package local.learning

import org.json.JSONException
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.io.DataInputStream
import java.io.File
import java.io.IOException
import java.io.InputStream
import java.io.OutputStream
import java.net.Proxy
import java.net.Socket
import java.net.URL
import java.security.GeneralSecurityException
import java.security.KeyStore
import java.security.MessageDigest
import java.security.Principal
import java.security.cert.CertificateException
import java.security.cert.X509Certificate
import javax.net.ssl.HttpsURLConnection
import javax.net.ssl.SSLContext
import javax.net.ssl.SSLEngine
import javax.net.ssl.X509ExtendedKeyManager
import javax.net.ssl.X509TrustManager

class TransferRejected(message: String, val identity: Boolean = false) : IOException(message)
internal class InventoryRequired : IOException("Mirror checkpoint expired")

object TransferClient {
    fun send(peer: Peer, manifest: String, assets: File, checkCurrent: () -> Unit = {}): String = protocol {
        checkCurrent()
        val client = Client(peer)
        val offer = client.json("POST", "/v1/offers", manifest)
        offer.optJSONObject("receipt")?.let { return@protocol it.toString() }
        val id = offer.getString("offer_id")
        if (!Regex("[A-Za-z0-9_-]+").matches(id)) throw IOException("Invalid receiver offer ID")
        val missing = offer.getJSONArray("missing")
        // Only files belonging to this capture can be sent, even if the receiver requests others.
        val declared = JSONObject(manifest).getJSONArray("assets")
        val digests = (0 until declared.length()).mapTo(HashSet()) { declared.getJSONObject(it).getString("digest") }
        for (index in 0 until missing.length()) {
            val digest = missing.getString(index)
            if (!transferDigest.matches(digest) || digest !in digests) {
                throw IOException("Receiver requested an undeclared asset")
            }
            val asset = File(assets, digest)
            if (!asset.isFile) throw TransferRejected("A local capture attachment is missing")
            checkCurrent()
            client.request("PUT", "/v1/offers/$id/assets/$digest", "application/octet-stream", asset.length()) { output ->
                asset.inputStream().use { it.copyTo(output) }
            }
        }
        checkCurrent()
        client.json("POST", "/v1/offers/$id/commit", "").getJSONObject("receipt").toString()
    }

    internal fun enroll(peer: Peer, body: String): JSONObject = protocol {
        Client(peer).json("POST", "/v1/pair", body)
    }

    internal fun mirrorDelta(peer: Peer, inventory: ByteArray): ByteArray? = protocol {
        Client(peer).exchange("POST", "/v1/mirror", "application/json", inventory.size.toLong(),
            body = { it.write(inventory) }, allowForbidden = true) { input, size ->
            if (size !in 0L..(64L * 1024 * 1024)) throw IOException("Invalid mirror delta length")
            ByteArray(size.toInt()).also { DataInputStream(input).readFully(it) }
        }
    }

    internal fun mirrorAsset(peer: Peer, digest: String, stage: OutputStream): Boolean = protocol {
        require(transferDigest.matches(digest)) { "Invalid asset digest" }
        Client(peer).exchange("POST", "/v1/mirror/assets/$digest", "application/octet-stream", 0,
            body = {}, allowForbidden = true) { input, size ->
            val limit = 256L * 1024 * 1024
            if (size > limit) throw IOException("Mirror asset is too large")
            val copied = input.copyMirrorAsset(stage, limit)
            if (size >= 0 && size != copied) throw IOException("Incomplete mirror asset")
            true
        } ?: false
    }

    private inline fun <T> protocol(operation: () -> T): T = try {
        operation()
    } catch (error: JSONException) {
        throw IOException("Invalid transfer JSON", error)
    } catch (error: GeneralSecurityException) {
        throw TransferRejected("Could not open the paired TLS identity", identity = true).apply { initCause(error) }
    }

    private class Client(private val peer: Peer) {
        private val endpoint = receiverEndpoint(peer.endpoint)
        private val pin = peer.pin.also { require(transferDigest.matches(it)) }
            .chunked(2).map { it.toInt(16).toByte() }.toByteArray()
        private val factory = SSLContext.getInstance("TLS").apply {
            val entry = transferKeyStore().getEntry(peer.alias, null) as? KeyStore.PrivateKeyEntry
                ?: throw TransferRejected("Pair again: the phone TLS identity is missing", identity = true)
            init(arrayOf(Identity(peer.alias, entry)), arrayOf(object : X509TrustManager {
                override fun getAcceptedIssuers(): Array<X509Certificate> = emptyArray()

                override fun checkClientTrusted(chain: Array<X509Certificate>, authType: String) {
                    throw CertificateException("Not a TLS server")
                }

                override fun checkServerTrusted(chain: Array<X509Certificate>, authType: String) {
                    if (!matchesPin(chain.firstOrNull())) throw CertificateException("Receiver TLS pin mismatch")
                }
            }), null)
        }.socketFactory

        private fun matchesPin(leaf: X509Certificate?): Boolean = leaf != null && MessageDigest.isEqual(
            pin, MessageDigest.getInstance("SHA-256").digest(leaf.encoded),
        )

        fun json(method: String, path: String, body: String): JSONObject {
            val bytes = body.toByteArray(Charsets.UTF_8)
            return JSONObject(request(method, path, "application/json", bytes.size.toLong()) { it.write(bytes) })
        }

        fun request(method: String, path: String, type: String, length: Long, body: (OutputStream) -> Unit): String =
            checkNotNull(exchange(method, path, type, length, body) { input, _ ->
                val response = ByteArrayOutputStream()
                val buffer = ByteArray(4096)
                while (true) {
                    val count = input.read(buffer)
                    if (count < 0) break
                    if (response.size() + count > 64 * 1024) throw IOException("Receiver reply is too large")
                    response.write(buffer, 0, count)
                }
                response.toString("UTF-8")
            })

        fun <T> exchange(
            method: String,
            path: String,
            type: String,
            length: Long,
            body: (OutputStream) -> Unit,
            allowForbidden: Boolean = false,
            read: (InputStream, Long) -> T,
        ): T? {
            val connection = URL(endpoint + path).openConnection(Proxy.NO_PROXY) as HttpsURLConnection
            try {
                connection.sslSocketFactory = factory
                // The pinned leaf, not its DNS name, identifies the Mac after its address changes.
                connection.hostnameVerifier = javax.net.ssl.HostnameVerifier { _, session ->
                    try {
                        matchesPin(session.peerCertificates.firstOrNull() as? X509Certificate)
                    } catch (_: IOException) {
                        false
                    } catch (_: GeneralSecurityException) {
                        false
                    }
                }
                connection.instanceFollowRedirects = false
                connection.connectTimeout = 5_000
                connection.readTimeout = if (path == "/v1/pair") 120_000 else 30_000
                connection.requestMethod = method
                connection.setRequestProperty("Connection", "close")
                connection.setRequestProperty("Content-Type", type)
                if (allowForbidden) connection.setRequestProperty("Accept-Encoding", "identity")
                if (path != "/v1/pair") connection.setRequestProperty("X-Library-Id", peer.libraryId)
                connection.doOutput = true
                connection.setFixedLengthStreamingMode(length)
                connection.outputStream.use(body)
                val status = connection.responseCode
                if (allowForbidden && status == 403) return null
                if (path == "/v1/mirror" && status == 428) throw InventoryRequired()
                when (status) {
                    403 -> throw TransferRejected("Receiver rejected this pairing; pair again", identity = true)
                    409 -> throw TransferRejected("Receiver reported a capture conflict")
                    507 -> throw TransferRejected("Receiver is out of storage")
                    400, 413, 415, 422 -> throw TransferRejected("Receiver rejected the capture (HTTP $status)")
                    410 -> throw IOException("Offer expired; retry from the manifest")
                    503 -> throw IOException("Receiver temporarily unavailable")
                    !in 200..299 -> throw IOException("Receiver returned HTTP $status")
                }
                val responseLength = connection.getHeaderField("Content-Length")?.toLongOrNull() ?: -1L
                return connection.inputStream.use { read(it, responseLength) }
            } finally {
                connection.disconnect()
            }
        }
    }

    private class Identity(private val alias: String, private val entry: KeyStore.PrivateKeyEntry) : X509ExtendedKeyManager() {
        private val chain = arrayOf(entry.certificate as X509Certificate)
        override fun getClientAliases(keyType: String?, issuers: Array<out Principal>?): Array<String>? =
            if (keyType == "EC") arrayOf(alias) else null

        override fun chooseClientAlias(keyType: Array<out String>?, issuers: Array<out Principal>?, socket: Socket?): String? =
            alias.takeIf { keyType?.contains("EC") == true }

        override fun chooseEngineClientAlias(keyType: Array<out String>?, issuers: Array<out Principal>?, engine: SSLEngine?): String? =
            chooseClientAlias(keyType, issuers, null)

        override fun getCertificateChain(alias: String?) = chain.takeIf { alias == this.alias }?.clone()
        override fun getPrivateKey(alias: String?) = entry.privateKey.takeIf { alias == this.alias }
        override fun getServerAliases(keyType: String?, issuers: Array<out Principal>?): Array<String>? = null
        override fun chooseServerAlias(keyType: String?, issuers: Array<out Principal>?, socket: Socket?): String? = null
    }
}
