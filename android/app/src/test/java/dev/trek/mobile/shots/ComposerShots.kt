package dev.trek.mobile.shots

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Shader
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import com.github.takahirom.roborazzi.RobolectricDeviceQualifiers
import com.github.takahirom.roborazzi.captureScreenRoboImage
import dev.trek.mobile.demo.DemoHost
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.Dictated
import dev.trek.mobile.model.PickedFile
import dev.trek.mobile.model.PickedPhoto
import dev.trek.mobile.model.Quote
import dev.trek.mobile.store.PairingStore
import dev.trek.mobile.store.Sealer
import dev.trek.mobile.ui.Dictation
import dev.trek.mobile.ui.LocalDictation
import dev.trek.mobile.ui.Screen
import dev.trek.mobile.ui.Tab
import dev.trek.mobile.ui.TrekRoot
import dev.trek.mobile.ui.theme.TrekTheme
import java.io.File
import java.nio.file.Files
import kotlin.math.sin
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import okhttp3.OkHttpClient
import org.junit.After
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.ParameterizedRobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * The composer's + and mic in a thread, light and dark, as [ScreenShots] draws screens: a draft,
 * photos and files picked, them going up, dictation listening, the + menu, and a sent message's
 * images in its bubble.
 */
@RunWith(ParameterizedRobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = RobolectricDeviceQualifiers.Pixel7)
class ComposerShots(private val name: String, private val mode: String) {
    companion object {
        /** Name and thread. */
        private val shots = listOf(
            "composer-draft" to "t-ratelimit",
            "composer-quoted" to "t-ratelimit",
            "composer-attached" to "t-ratelimit",
            "composer-uploading" to "t-ratelimit",
            "composer-listening" to "t-ratelimit",
            "composer-heard" to "t-ratelimit",
            "attach-menu" to "t-inbox",
            "offline-working" to "t-offline",
        )

        @JvmStatic
        @ParameterizedRobolectricTestRunner.Parameters(name = "{0}-{1}")
        fun cases() = shots.flatMap { (n) -> listOf(arrayOf<Any>(n, "light"), arrayOf<Any>(n, "dark")) }
    }

    @get:Rule val compose = createComposeRule()

    private object Plain : Sealer {
        override fun seal(plain: ByteArray) = plain
        override fun open(sealed: ByteArray) = sealed
    }

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    @After fun stop() = scope.cancel()

    /** A photo as the picker would hand one over: a dusk, or a sea. */
    private fun photo(top: Int, bottom: Int): PickedPhoto {
        val b = Bitmap.createBitmap(300, 300, Bitmap.Config.ARGB_8888)
        val p = Paint().apply { shader = LinearGradient(0f, 0f, 300f, 300f, top, bottom, Shader.TileMode.CLAMP) }
        Canvas(b).drawRect(0f, 0f, 300f, 300f, p)
        return PickedPhoto(b)
    }

    private fun file(name: String, size: Long, video: Boolean = false, progress: Double? = null) =
        PickedFile(File("/nonexistent/$name"), name, size, video, duration = if (video) 42.0 else null, progress = progress)

    @Test fun shot() {
        val tid = shots.first { it.first == name }.second
        val key = "${DemoHost.ID}:$tid"
        val model = AppModel(
            PairingStore(File(Files.createTempDirectory("trek").toFile(), "p.bin"), Plain),
            OkHttpClient(), scope, "shots", { "Phone" },
        ).also { it.startDemo() }
        if (name.startsWith("composer-") && name != "composer-listening") model.keepDraft(key, "Please use Postgres")
        if (name == "composer-quoted") model.keepDraft(key, Quote.prepend(listOf(
            Quote("a sliding window", from = "assistant"),
            Quote("The counters go in Redis, so every instance of the server sees the same ones", from = "assistant"),
        ), "Does this still hold with Postgres?"))
        val attached = model.attachments(key)
        if (name == "composer-attached" || name == "composer-uploading") {
            attached.photos.add(photo(0xFF5B5BD6.toInt(), 0xFFF08A4B.toInt()))
            attached.photos.add(photo(0xFF2E8FBF.toInt(), 0xFFB8E3F2.toInt()))
            attached.files.add(file("IMG_0042.MOV", 18_400_000, video = true, progress = if (name == "composer-uploading") 0.4 else null))
            attached.files.add(file("Rate limits.pdf", 820_000))
            attached.uploading = name == "composer-uploading"
        }
        val context = RuntimeEnvironment.getApplication()
        val voice = Dictation(context).takeIf { name == "composer-listening" || name == "composer-heard" }?.apply {
            val levels = List(64) { i -> if (i < 20) 0f else (0.25f + 0.6f * kotlin.math.abs(sin(i * 0.7f))).coerceIn(0f, 1f) }
            showing(if (name == "composer-heard") Dictated("the counters", "should go in") else Dictated(), if (name == "composer-heard") levels else emptyList())
        }
        if (mode == "dark") RuntimeEnvironment.setQualifiers("+night")
        compose.setContent {
            TrekTheme {
                CompositionLocalProvider(LocalDictation provides voice) {
                    TrekRoot(model, startTab = Tab.Threads, start = listOf(Screen.Thread(key)))
                }
            }
        }
        compose.waitUntil(10_000) { model.ui.value.threads.isNotEmpty() }
        settle(8)
        if (name == "attach-menu") {
            compose.onNodeWithTag("attach").performClick()
            settle(4)
        }
        captureScreenRoboImage("build/outputs/roborazzi/$name-$mode.png")
    }

    private fun settle(times: Int) {
        repeat(times) {
            Thread.sleep(150)
            compose.mainClock.advanceTimeBy(250)
        }
        compose.waitForIdle()
    }
}
