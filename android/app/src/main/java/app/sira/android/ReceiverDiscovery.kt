package app.sira.android

import android.content.Context
import android.net.nsd.NsdManager
import android.net.nsd.NsdServiceInfo
import android.os.Build
import java.net.Inet4Address
import java.util.concurrent.ArrayBlockingQueue
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit

object ReceiverDiscovery {
    // TXT records only pick an address; TransferClient still authenticates its TLS leaf.
    @Suppress("DEPRECATION")
    fun find(context: Context, peer: Peer): Peer {
        val nsd = context.getSystemService(NsdManager::class.java) ?: return peer
        val candidates = LinkedBlockingQueue<NsdServiceInfo>(32)
        val failed = NsdServiceInfo()
        val deadline = System.nanoTime() + TimeUnit.SECONDS.toNanos(3)
        val discovery = object : NsdManager.DiscoveryListener {
            override fun onDiscoveryStarted(type: String) = Unit
            override fun onDiscoveryStopped(type: String) = Unit
            override fun onStopDiscoveryFailed(type: String, error: Int) = Unit
            override fun onServiceLost(service: NsdServiceInfo) = Unit
            override fun onStartDiscoveryFailed(type: String, error: Int) { candidates.offer(failed) }
            override fun onServiceFound(service: NsdServiceInfo) { candidates.offer(service) }
        }
        var started = false
        try {
            nsd.discoverServices("_learning._tcp.", NsdManager.PROTOCOL_DNS_SD, discovery)
            started = true
            while (true) {
                val remaining = deadline - System.nanoTime()
                if (remaining <= 0) return peer
                val candidate = candidates.poll(remaining, TimeUnit.NANOSECONDS) ?: return peer
                if (candidate === failed) return peer
                val result = ArrayBlockingQueue<NsdServiceInfo>(1)
                nsd.resolveService(candidate, object : NsdManager.ResolveListener {
                    override fun onResolveFailed(service: NsdServiceInfo, error: Int) { result.offer(failed) }
                    override fun onServiceResolved(service: NsdServiceInfo) { result.offer(service) }
                })
                val service = result.poll(deadline - System.nanoTime(), TimeUnit.NANOSECONDS) ?: return peer
                if (service === failed || service.attributes["library_id"]?.toString(Charsets.UTF_8) != peer.libraryId) continue
                val host = if (Build.VERSION.SDK_INT >= 34) {
                    service.hostAddresses.filterIsInstance<Inet4Address>().firstOrNull()
                } else {
                    service.host as? Inet4Address
                }
                if (host != null && service.port in 1..65535) {
                    return peer.copy(endpoint = "https://${host.hostAddress}:${service.port}")
                }
            }
        } catch (_: SecurityException) {
            return peer
        } catch (_: InterruptedException) {
            Thread.currentThread().interrupt()
            return peer
        } finally {
            if (started) {
                try {
                    nsd.stopServiceDiscovery(discovery)
                } catch (_: IllegalArgumentException) {
                    // Discovery already stopped, for example after a failed start callback.
                } catch (_: SecurityException) {
                    // Local-network permission was lost during discovery.
                }
            }
        }
    }
}
