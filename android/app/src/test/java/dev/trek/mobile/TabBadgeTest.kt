package dev.trek.mobile

import android.graphics.Bitmap
import android.graphics.Canvas
import android.view.View
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.toPixelMap
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.unit.dp
import dev.trek.mobile.ui.Tab
import dev.trek.mobile.ui.TabBar
import dev.trek.mobile.ui.rememberBottomBars
import dev.trek.mobile.ui.theme.LocalTrek
import dev.trek.mobile.ui.theme.TrekColors
import dev.trek.mobile.ui.theme.TrekTheme
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = "w390dp-h844dp-xhdpi")
class TabBadgeTest {
    @get:Rule val compose = createComposeRule()

    @Test fun selectionNeverPaintsOverTheBadge() {
        val selected = mutableStateOf(Tab.Threads)
        val count = mutableIntStateOf(1)
        val palette = mutableStateOf(TrekColors.Paper)
        lateinit var view: View
        compose.setContent {
            view = LocalView.current
            TrekTheme {
                CompositionLocalProvider(LocalTrek provides palette.value) {
                    Box(Modifier.fillMaxWidth().height(120.dp).background(palette.value.window)) {
                        TabBar(rememberBottomBars(), Tab.entries, selected.value, selected.value, count.intValue) {}
                    }
                }
            }
        }
        // Capture the whole bar. Capturing Threads alone misses the neighbouring pill painted over it.
        for (colors in listOf(TrekColors.Paper, TrekColors.Night)) {
            var previousWidth = 0
            for (number in listOf(1, 11, 123)) {
                var reference: Set<Int>? = null
                for (tab in Tab.entries) {
                    compose.runOnIdle { palette.value = colors; count.intValue = number; selected.value = tab }
                    val pixels = compose.runOnIdle {
                        Bitmap.createBitmap(view.width, view.height, Bitmap.Config.ARGB_8888).also {
                            view.draw(Canvas(it))
                        }.asImageBitmap().toPixelMap()
                    }
                    val red = buildSet {
                        for (y in 0 until pixels.height) for (x in 0 until pixels.width / 3) {
                            val pixel = pixels[x, y]
                            if (pixel.red > .96f && pixel.green < .26f) add(y * pixels.width + x)
                        }
                    }
                    val case = "dark=${colors.dark}, count=$number, tab=$tab"
                    assertTrue(case, red.isNotEmpty())
                    if (reference == null) {
                        reference = red
                        val width = red.maxOf { it % pixels.width } - red.minOf { it % pixels.width }
                        assertTrue("$case, width=$width, previous=$previousWidth", width > previousWidth)
                        previousWidth = width
                    } else {
                        assertEquals(case, reference.size, red.size)
                        assertTrue(case, reference == red)
                    }
                }
            }
        }
    }
}
