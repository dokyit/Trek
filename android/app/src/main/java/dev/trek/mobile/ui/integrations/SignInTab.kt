package dev.trek.mobile.ui.integrations

import android.app.Activity
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.IBinder
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalContext
import androidx.core.app.NotificationCompat
import dev.trek.mobile.MainActivity
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.net.SignInBrowser
import java.lang.ref.WeakReference
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull

/**
 * A sign-in's page in a tab of the user's browser over Trek, as Android does it: it belongs to
 * Trek's own task, so closing it is being back in Trek.
 */
class SignInTab(private val app: Context, private val front: StateFlow<Boolean>) : SignInBrowser {

    override suspend fun show(page: String) = show(page, false)

    override suspend fun show(page: String, fresh: Boolean) = withContext(Dispatchers.Main) {
        // Asked for as the user left: it opens when they're back, never over another app.
        front.first { it }
        val from = over.get() ?: throw RequestFailed("The sign-in page didn't open. Try again.")
        // Kept awake: the computer's link and the port the page comes back to are Trek's.
        isOpen = true
        SignInService.start(app)
        try {
            try {
                from.startActivity(tab(from, page, fresh))
            } catch (_: ActivityNotFoundException) {
                throw RequestFailed("This phone has no browser to sign in with.")
            }
            withTimeoutOrNull(OPENS_MS) { front.first { !it } } ?: throw RequestFailed("The sign-in page didn't open. Try again.")
            front.first { it }
            Unit
        } finally {
            isOpen = false
            SignInService.stop(app)
        }
    }

    /** Back to Trek, which closes the tab over it. */
    override fun close() {
        if (front.value) return
        // From behind the tab this may be refused: then the page's own way back does it.
        runCatching {
            app.startActivity(Intent(app, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP))
        }
    }

    private fun tab(from: Context, page: String, fresh: Boolean) = Intent(Intent.ACTION_VIEW, Uri.parse(page)).apply {
        // What makes a browser show it as a tab over the app that asked.
        putExtras(Bundle().apply { putBinder("android.support.customtabs.extra.SESSION", null) })
        // One more account: none of those the browser knows. A browser that can't do it leaves it out.
        if (fresh) putExtra("androidx.browser.customtabs.extra.ENABLE_EPHEMERAL_BROWSING", true)
        // The browser, even where an app has taken the page's address for itself.
        val any = Intent(Intent.ACTION_VIEW, Uri.parse("https://")).addCategory(Intent.CATEGORY_BROWSABLE)
        val browser = from.packageManager.resolveActivity(any, PackageManager.MATCH_DEFAULT_ONLY)?.activityInfo?.packageName
        if (browser != null && browser != "android") setPackage(browser)
    }

    companion object {
        private const val OPENS_MS = 6_000L
        /** A sign-in's page is over Trek, or about to be. */
        @Volatile var isOpen = false
            private set
        private var over = WeakReference<Activity>(null)

        /** The activity a page opens over: the one in front now, which a turn of the phone makes anew. */
        fun over(activity: Activity) { over = WeakReference(activity) }
    }
}

@Composable
fun signInTab(model: AppModel): SignInBrowser {
    val app = LocalContext.current.applicationContext
    return remember(model) { SignInTab(app, model.front) }
}

/**
 * Holds Trek awake while a sign-in's page is over it: Android stops a hidden app after a moment,
 * and a trip to a password manager takes longer. Its line says only that a sign-in is open.
 */
class SignInService : Service() {
    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        getSystemService(NotificationManager::class.java)
            .createNotificationChannel(NotificationChannel(CHANNEL, "Signing in", NotificationManager.IMPORTANCE_LOW))
        val line = NotificationCompat.Builder(this, CHANNEL).setSmallIcon(R.drawable.trek_mark).setContentTitle("Signing in")
            .setContentText("Finish in the browser, then come back to Trek.").setSilent(true)
            // As Trek's icon does it: to Trek with the page still over it.
            .setContentIntent(packageManager.getLaunchIntentForPackage(packageName)?.let { PendingIntent.getActivity(this, 0, it, PendingIntent.FLAG_IMMUTABLE) })
            .build()
        // Without it the sign-in still works; it may only need the tab closed by hand.
        runCatching {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) startForeground(ID, line, ServiceInfo.FOREGROUND_SERVICE_TYPE_SHORT_SERVICE)
            else startForeground(ID, line)
        }.onFailure { stopSelf() }
        return START_NOT_STICKY
    }

    // After three minutes Android may put Trek to sleep behind the page. An answer that comes then
    // waits at the port, and is taken as Trek is opened again (LoopbackSignIn).
    override fun onTimeout(startId: Int) = stopSelf()

    companion object {
        private const val CHANNEL = "sign-in"
        private const val ID = 7

        fun start(context: Context) { runCatching { context.startService(Intent(context, SignInService::class.java)) } }
        fun stop(context: Context) { context.stopService(Intent(context, SignInService::class.java)) }
    }
}
