package io.github.smolsame.fuka.work

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.job.JobInfo
import android.app.job.JobParameters
import android.app.job.JobScheduler
import android.app.job.JobService
import android.content.BroadcastReceiver
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.SystemClock
import io.github.smolsame.fuka.Fuka
import io.github.smolsame.fuka.MainActivity
import io.github.smolsame.fuka.R
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import uniffi.fuka_mobile.Hold
import uniffi.fuka_mobile.ImportOutcome

/**
 * Work that goes on with the app closed. The core does it by itself. What this adds is Android's
 * leave to keep running, on the kind of network the work wants, behind a notification.
 */
enum class Errand(val id: Int) {
    Downloads(1),
    Import(2);

    fun run(context: Context) {
        val scheduler = context.getSystemService(JobScheduler::class.java)
        // scheduling one that runs already would stop it first
        if (scheduler.getPendingJob(id) != null) return
        val wifi = this == Downloads && Fuka.core.settings().downloadOnWifiOnly
        fun job(asked: Boolean) = JobInfo.Builder(id, ComponentName(context, ErrandService::class.java))
            .setRequiredNetworkType(if (wifi) JobInfo.NETWORK_TYPE_UNMETERED else JobInfo.NETWORK_TYPE_ANY)
            .apply { if (asked && Build.VERSION.SDK_INT >= 34) setUserInitiated(true) }
            .build()
        // a job the listener asked for runs as long as it takes, but starts only from the screen
        val taken = Build.VERSION.SDK_INT >= 34 &&
            runCatching { scheduler.schedule(job(true)) }.getOrNull() == JobScheduler.RESULT_SUCCESS
        if (!taken) scheduler.schedule(job(false))
    }

    /** Schedules it again, for a change of the network it may use. */
    fun reschedule(context: Context) {
        val scheduler = context.getSystemService(JobScheduler::class.java)
        if (scheduler.getPendingJob(id) == null) return
        scheduler.cancel(id)
        run(context)
    }
}

class ErrandService : JobService() {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private val running = mutableMapOf<Int, Job>()

    override fun onStartJob(params: JobParameters): Boolean {
        val errand = Errand.entries.firstOrNull { it.id == params.jobId } ?: return false
        Notices.prepare(this)
        // Android wants to see one within seconds of the start
        show(params, errand, Notices.working(this, errand, null))
        running[params.jobId] = scope.launch {
            val again = follow(params, errand)
            hide(errand)
            if (errand == Errand.Import) Fuka.imported.value?.outcome?.let { Notices.imported(this@ErrandService, it) }
            jobFinished(params, again)
        }
        return true
    }

    /** Keeps the notification up to date until the work is over. Answers whether some is left. */
    private suspend fun follow(params: JobParameters, errand: Errand): Boolean {
        var stuck: Long? = null
        var shown: Any? = null
        while (true) {
            val state: Any? = when (errand) {
                Errand.Downloads -> Fuka.core.downloadProgress()
                Errand.Import -> if (Fuka.importing.value) Fuka.core.importProgress() ?: Unit else null
            }
            if (state == null) return false
            if (state != shown) show(params, errand, Notices.working(this, errand, state))
            shown = state
            // nothing moves without a sign-in, so it makes way until there may be one
            val held = (state as? uniffi.fuka_mobile.DownloadProgress)?.hold
            if (held == Hold.OFFLINE || held == Hold.METERED) {
                val since = stuck ?: SystemClock.elapsedRealtime().also { stuck = it }
                if (SystemClock.elapsedRealtime() - since > STUCK) return true
            } else {
                stuck = null
            }
            delay(TICK)
        }
    }

    private fun show(params: JobParameters, errand: Errand, notice: Notification) {
        if (Build.VERSION.SDK_INT >= 34) {
            setNotification(params, errand.id, notice, JOB_END_NOTIFICATION_POLICY_REMOVE)
        } else {
            getSystemService(NotificationManager::class.java).notify(errand.id, notice)
        }
    }

    private fun hide(errand: Errand) {
        getSystemService(NotificationManager::class.java).cancel(errand.id)
    }

    /** The network went, or Android wants the room. What is left goes on when it lets it. */
    override fun onStopJob(params: JobParameters): Boolean {
        running.remove(params.jobId)?.cancel()
        val errand = Errand.entries.firstOrNull { it.id == params.jobId } ?: return false
        hide(errand)
        return errand == Errand.Downloads && Fuka.core.downloadProgress() != null
    }

    private companion object {
        const val TICK = 1_000L
        const val STUCK = 60_000L
    }
}

/** The button on a notification that gives its work up. */
class StopReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        when (intent.action) {
            Errand.Downloads.name -> Fuka.core.stopDownloads()
            Errand.Import.name -> Fuka.core.stopImport()
        }
    }
}

private object Notices {
    private const val CHANNEL = "work"
    private const val DONE = 3
    private const val WHOLE = 1000

    fun prepare(context: Context) {
        context.getSystemService(NotificationManager::class.java).createNotificationChannel(
            NotificationChannel(CHANNEL, context.getString(R.string.work_channel), NotificationManager.IMPORTANCE_LOW),
        )
    }

    private fun blank(context: Context) = Notification.Builder(context, CHANNEL)
        .setSmallIcon(R.drawable.ic_fuka)
        .setContentIntent(
            PendingIntent.getActivity(
                context,
                1,
                Intent(context, MainActivity::class.java),
                PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
            ),
        )

    fun working(context: Context, errand: Errand, state: Any?): Notification {
        val stop = PendingIntent.getBroadcast(
            context,
            errand.id,
            Intent(context, StopReceiver::class.java).setAction(errand.name),
            PendingIntent.FLAG_IMMUTABLE,
        )
        val (title, detail, share) = when (state) {
            is uniffi.fuka_mobile.DownloadProgress -> Triple(
                context.getString(R.string.downloading),
                held(context, state.hold)
                    ?: context.getString(R.string.progress_count, state.done.toInt(), state.total.toInt()),
                state.fraction,
            )
            is uniffi.fuka_mobile.ImportProgress -> Triple(
                context.getString(R.string.importing),
                importLine(context, state),
                if (state.total > 0u) state.looked.toFloat() / state.total.toFloat() else null,
            )
            else -> Triple(
                context.getString(if (errand == Errand.Import) R.string.importing else R.string.downloading),
                null,
                null,
            )
        }
        return blank(context)
            .setContentTitle(title)
            .setContentText(detail)
            .setProgress(WHOLE, ((share ?: 0f) * WHOLE).toInt(), share == null)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .addAction(Notification.Action.Builder(null, context.getString(R.string.cancel), stop).build())
            .build()
    }

    /** Says an import is over, when there is no screen to say it on. */
    fun imported(context: Context, outcome: ImportOutcome) {
        if (Fuka.visible) return
        context.getSystemService(NotificationManager::class.java).notify(
            DONE,
            blank(context)
                .setContentTitle(context.getString(R.string.import_spotify))
                .setContentText(outcomeLine(context, outcome))
                .setAutoCancel(true)
                .build(),
        )
    }
}

/** Why the downloads wait, or `null` when they do not. */
fun held(context: Context, hold: Hold): String? = when (hold) {
    Hold.NOTHING -> null
    Hold.OFFLINE -> context.getString(R.string.hold_offline)
    Hold.METERED -> context.getString(R.string.hold_metered)
    Hold.RESTING -> context.getString(R.string.hold_resting)
}

fun importLine(context: Context, state: uniffi.fuka_mobile.ImportProgress): String = when {
    state.total == 0u -> context.getString(R.string.import_reading)
    state.waiting -> context.getString(R.string.import_waiting)
    else -> context.getString(R.string.import_matching, state.looked.toInt(), state.total.toInt())
}

fun outcomeLine(context: Context, outcome: ImportOutcome?): String = when (outcome) {
    null -> context.getString(R.string.import_failed)
    is ImportOutcome.Cancelled -> context.getString(R.string.import_cancelled)
    is ImportOutcome.Nothing ->
        context.getString(if (outcome.cutShort) R.string.import_stopped else R.string.import_nothing)
    is ImportOutcome.Unreadable -> context.getString(
        when (outcome.why) {
            uniffi.fuka_mobile.ImportTrouble.NOT_A_LIST -> R.string.import_not_a_list
            uniffi.fuka_mobile.ImportTrouble.PRIVATE -> R.string.import_private
            uniffi.fuka_mobile.ImportTrouble.CHANGED -> R.string.import_changed
            uniffi.fuka_mobile.ImportTrouble.EMPTY -> R.string.import_empty
            uniffi.fuka_mobile.ImportTrouble.FILE -> R.string.import_file
        },
    )
    is ImportOutcome.Made -> listOfNotNull(
        context.getString(R.string.import_made, outcome.names.joinToString(), outcome.found.toInt()),
        context.getString(R.string.import_missing, outcome.missing.toInt()).takeIf { outcome.missing > 0u },
        context.getString(R.string.import_truncated).takeIf { outcome.truncated },
        context.getString(R.string.import_cut_short).takeIf { outcome.cutShort },
    ).joinToString(" ")
}
