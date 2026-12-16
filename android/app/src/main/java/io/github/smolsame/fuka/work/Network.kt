package io.github.smolsame.fuka.work

import android.content.Context
import android.net.ConnectivityManager
import android.net.Network as Link
import android.net.NetworkCapabilities
import io.github.smolsame.fuka.Fuka
import kotlinx.coroutines.launch

/** Tells the core what network the phone is on, for the quality, the downloads and the way back. */
object Network {
    fun watch(context: Context) {
        val manager = context.getSystemService(ConnectivityManager::class.java)
        // without a network nothing below is called until there is one
        if (manager.activeNetwork == null) Fuka.core.setNetwork(false, false)
        manager.registerDefaultNetworkCallback(
            object : ConnectivityManager.NetworkCallback() {
                private var lost = manager.activeNetwork == null

                override fun onCapabilitiesChanged(network: Link, can: NetworkCapabilities) {
                    val free = can.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED) ||
                        can.hasCapability(NetworkCapabilities.NET_CAPABILITY_TEMPORARILY_NOT_METERED)
                    Fuka.core.setNetwork(true, !free)
                    if (lost) Fuka.scope.launch { Fuka.reconnected() }
                    lost = false
                }

                override fun onLost(network: Link) {
                    lost = true
                    Fuka.core.setNetwork(false, false)
                }
            },
        )
    }
}
