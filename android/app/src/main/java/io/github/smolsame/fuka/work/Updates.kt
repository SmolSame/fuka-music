package io.github.smolsame.fuka.work

import android.content.Context
import android.util.Log
import androidx.core.content.edit
import io.github.smolsame.fuka.BuildConfig
import io.github.smolsame.fuka.Fuka
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.net.HttpURLConnection
import java.net.URL

/** A version of Fuka newer than this one, and the page it is downloaded from. */
data class Release(val version: String, val page: String)

/** Looks on GitHub for a newer version, once a day at most unless the listener asks. */
object Updates {
    private const val LATEST = "https://api.github.com/repos/SmolSame/fuka-music/releases/latest"
    private const val PAGES = "https://github.com/SmolSame/fuka-music/"
    private const val DAY = 24 * 60 * 60 * 1000L
    private const val LOOKED = "looked"
    private const val DISMISSED = "dismissed"

    private val _release = MutableStateFlow<Release?>(null)
    val release = _release.asStateFlow()

    private fun notes(context: Context) = context.getSharedPreferences("updates", Context.MODE_PRIVATE)

    fun look(context: Context) {
        if (!Fuka.core.settings().checkUpdates) return
        if (System.currentTimeMillis() - notes(context).getLong(LOOKED, 0) in 0..DAY) return
        val dismissed = notes(context).getString(DISMISSED, null)
        Fuka.scope.launch { if (ask(context).getOrNull()?.version == dismissed) _release.value = null }
    }

    /** Looks now, and answers the newer version or `null` when this is the newest. */
    suspend fun ask(context: Context): Result<Release?> = try {
        Result.success(fetch()).also { found ->
            notes(context).edit { putLong(LOOKED, System.currentTimeMillis()) }
            _release.value = found.getOrNull()
        }
    } catch (cancelled: CancellationException) {
        throw cancelled
    } catch (error: Exception) {
        Log.w("fuka", "updates: cannot look for a new version: $error")
        Result.failure(error)
    }

    fun dismiss(context: Context) {
        _release.value?.let { release -> notes(context).edit { putString(DISMISSED, release.version) } }
        _release.value = null
    }

    private suspend fun fetch(): Release? = withContext(Dispatchers.IO) {
        val link = URL(LATEST).openConnection() as HttpURLConnection
        try {
            link.connectTimeout = 15_000
            link.readTimeout = 15_000
            // Android's own agent would name the phone
            link.setRequestProperty("User-Agent", "Fuka")
            link.setRequestProperty("Accept", "application/vnd.github+json")
            // nothing is released yet
            if (link.responseCode == HttpURLConnection.HTTP_NOT_FOUND) return@withContext null
            val body = JSONObject(link.inputStream.bufferedReader().use { it.readText() })
            val version = body.getString("tag_name").removePrefix("v")
            val page = body.getString("html_url")
            Release(version, page).takeIf { page.startsWith(PAGES) && newer(version, BuildConfig.VERSION_NAME) }
        } finally {
            link.disconnect()
        }
    }

    /** Whether version [one] comes after [other], by their numbers alone. */
    fun newer(one: String, other: String): Boolean {
        fun parts(version: String) = version.substringBefore('-').split('.').map { it.toIntOrNull() ?: 0 }
        val (a, b) = parts(one) to parts(other)
        for (index in 0 until maxOf(a.size, b.size)) {
            val difference = (a.getOrNull(index) ?: 0) - (b.getOrNull(index) ?: 0)
            if (difference != 0) return difference > 0
        }
        return false
    }
}
