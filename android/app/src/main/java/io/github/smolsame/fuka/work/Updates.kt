package io.github.smolsame.fuka.work

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.os.Build
import android.util.Log
import androidx.core.content.IntentCompat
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
import java.io.IOException
import java.io.OutputStream
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest

/** The app file of a release, with the SHA-256 GitHub gives for it. */
data class Package(val link: String, val size: Long, val digest: String?)

/** A version of Fuka newer than this one, the page that tells of it and its app file. */
data class Release(val version: String, val page: String, val file: Package?)

/** Where an update the listener asked for stands. */
sealed interface Installing {
    data object Idle : Installing
    data class Fetching(val share: Float) : Installing
    /** Android has the file, and asks the listener itself or restarts the app. */
    data object Handed : Installing
    data object Failed : Installing
}

/** Looks on GitHub for a newer version, once a day at most unless the listener asks. */
object Updates {
    private const val LATEST = "https://api.github.com/repos/SmolSame/fuka-music/releases/latest"
    private const val PAGES = "https://github.com/SmolSame/fuka-music/"
    private const val DAY = 24 * 60 * 60 * 1000L
    private const val LOOKED = "looked"
    private const val DISMISSED = "dismissed"

    private val _release = MutableStateFlow<Release?>(null)
    val release = _release.asStateFlow()

    private val _installing = MutableStateFlow<Installing>(Installing.Idle)
    val installing = _installing.asStateFlow()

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

    /**
     * Downloads [release] and hands it to Android, which installs it only when it is signed with the
     * key of the Fuka that is here. Songs and settings stay.
     */
    fun install(context: Context, release: Release) {
        val file = release.file ?: return
        if (_installing.value is Installing.Fetching) return
        _installing.value = Installing.Fetching(0f)
        Fuka.scope.launch {
            _installing.value = try {
                withContext(Dispatchers.IO) { hand(context, file) }
                Installing.Handed
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                Log.w("fuka", "updates: cannot install ${release.version}: $error")
                Installing.Failed
            }
        }
    }

    /** What Android says of the update it was handed. */
    fun heard(status: Int, message: String?) {
        // a listener who turned it down may press the button again
        _installing.value = when (status) {
            PackageInstaller.STATUS_SUCCESS, PackageInstaller.STATUS_FAILURE_ABORTED -> Installing.Idle
            else -> Installing.Failed.also { Log.w("fuka", "updates: Android refused the update: $status $message") }
        }
    }

    private fun hand(context: Context, file: Package) {
        val installer = context.packageManager.packageInstaller
        // what an earlier try left behind
        installer.mySessions.forEach { runCatching { installer.abandonSession(it.sessionId) } }
        val wanted = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL)
        wanted.setAppPackageName(context.packageName)
        wanted.setSize(file.size)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            // an app that installed itself may update itself without a second question
            wanted.setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED)
        }
        val id = installer.createSession(wanted)
        try {
            installer.openSession(id).use { session ->
                session.openWrite("fuka.apk", 0, file.size).use { out ->
                    copy(file, out)
                    session.fsync(out)
                }
                val answer = PendingIntent.getBroadcast(
                    context,
                    id,
                    Intent(context, InstallReceiver::class.java),
                    // Android adds its answer to the intent
                    PendingIntent.FLAG_UPDATE_CURRENT or
                        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) PendingIntent.FLAG_MUTABLE else 0,
                )
                session.commit(answer.intentSender)
            }
        } catch (error: Exception) {
            runCatching { installer.abandonSession(id) }
            throw error
        }
    }

    private fun copy(file: Package, out: OutputStream) {
        val link = URL(file.link).openConnection() as HttpURLConnection
        try {
            link.connectTimeout = 15_000
            link.readTimeout = 30_000
            link.setRequestProperty("User-Agent", "Fuka")
            if (link.responseCode != HttpURLConnection.HTTP_OK) throw IOException("GitHub answered ${link.responseCode}")
            val sum = MessageDigest.getInstance("SHA-256")
            val buffer = ByteArray(64 * 1024)
            var read = 0L
            link.inputStream.use { input ->
                while (true) {
                    val count = input.read(buffer)
                    if (count < 0) break
                    out.write(buffer, 0, count)
                    sum.update(buffer, 0, count)
                    read += count
                    _installing.value = Installing.Fetching((read.toFloat() / file.size).coerceIn(0f, 1f))
                }
            }
            if (read != file.size) throw IOException("the file stopped at $read of ${file.size} bytes")
            val digest = sum.digest().joinToString("") { "%02x".format(it) }
            if (file.digest != null && digest != file.digest) throw IOException("the file is not the one GitHub lists")
        } finally {
            link.disconnect()
        }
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
            Release(version, page, file(body)).takeIf { page.startsWith(PAGES) && newer(version, BuildConfig.VERSION_NAME) }
        } finally {
            link.disconnect()
        }
    }

    private fun file(release: JSONObject): Package? {
        val assets = release.optJSONArray("assets") ?: return null
        return (0 until assets.length()).map(assets::getJSONObject)
            .firstOrNull { it.optString("name").endsWith("-android.apk") }
            ?.let { asset ->
                val digest = asset.optString("digest").removePrefix("sha256:").takeIf { it.length == 64 }
                Package(asset.getString("browser_download_url"), asset.getLong("size"), digest)
            }
            ?.takeIf { it.link.startsWith(PAGES) && it.size > 0 }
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

/** Hears what becomes of an update, and shows the question Android wants answered first. */
class InstallReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val status = intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)
        if (status != PackageInstaller.STATUS_PENDING_USER_ACTION) {
            Updates.heard(status, intent.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE))
            return
        }
        val question = IntentCompat.getParcelableExtra(intent, Intent.EXTRA_INTENT, Intent::class.java) ?: return
        runCatching { context.startActivity(question.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }
            .onFailure { Updates.heard(PackageInstaller.STATUS_FAILURE, it.toString()) }
    }
}
