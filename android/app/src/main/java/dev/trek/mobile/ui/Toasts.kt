package dev.trek.mobile.ui

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.AnimationSpec
import androidx.compose.animation.core.tween
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.ui.input.pointer.util.VelocityTracker
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.trek.mobile.R
import dev.trek.mobile.model.Shown
import dev.trek.mobile.model.Toast
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.filterNot
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.onEach
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

/** Where a finger has a toast, and whether letting go there sends it away (the iPhone's `ToastOverlay`). In dp. */
object ToastDrag {
    /** How far the finger goes before it has the toast. */
    const val START = 4f

    /** Up, the way out, follows the finger; down there's nowhere to go: it gives less the further it's pulled. */
    fun offset(moved: Float): Float = if (moved < 0) moved else Fling.rubberBand(moved, 80f)

    /** Let go after [moved], at [velocity] a second: gone when it was on its way up, far or fast enough. */
    fun leaves(moved: Float, velocity: Float): Boolean = velocity <= 0 && (moved < -28 || moved + Fling.carry(velocity) < -80)
}

/** The text size from which iOS counts it as large: the words get more lines. */
private const val LARGE_TEXT = 1.6f

/** The toast a page or a sheet shows, and how long it stays. */
@Stable
class ToastState {
    var toast by mutableStateOf<Toast?>(null)
        private set
    /** It's up, or on its way there. */
    var up by mutableStateOf(false)
        private set
    /** A finger is on it: it stays. */
    var held by mutableStateOf(false)
    /** Which toast it is: the same words twice are two. */
    var count by mutableIntStateOf(0)
        private set

    /** Shows [t] for its time, and two seconds more after a finger let go of it. A newer one takes its place at once. */
    suspend fun show(t: Toast) {
        // A finger on the last one is on this one now: [held] stays as it is.
        toast = t
        count++
        up = true
        val mine = count
        try {
            var left = t.ms
            while (up) {
                withTimeoutOrNull(left) { snapshotFlow { held || !up }.first { it } } ?: break
                snapshotFlow { held && up }.first { !it }
                left = AFTER_HOLD
            }
        } finally {
            if (count == mine) up = false
        }
    }

    /** Swiped away: gone now. */
    fun dismiss() {
        held = false
        up = false
    }

    private companion object { const val AFTER_HOLD = 2_000L }
}

/** Shows each notice for its time; a newer one takes the older one's place at once. */
@Composable
fun CollectToasts(notices: Flow<Toast>, state: ToastState) {
    // Each toast reaches one screen: the sheet over this one, not the page behind it.
    if (LocalCovered.current) return
    val view = LocalView.current
    LaunchedEffect(notices) {
        notices.collectLatest { t ->
            if (t.isError) Haptics.reject(view)
            state.show(t)
        }
    }
}

/** A sheet's own toasts, drawn over the sheet (a window of its own, which covers the app's). */
@Composable
fun BoxScope.ShownToasts(from: Flow<Shown>) {
    val state = remember { ToastState() }
    CollectShown(from, state)
    Toasts(state, "shown")
}

/** Shows what [from] says in [state], whichever window draws it. */
@Composable
fun CollectShown(from: Flow<Shown>, state: ToastState) {
    val view = LocalView.current
    LaunchedEffect(Unit) {
        // What's only spoken leaves the toast that's up alone.
        from.onEach { if (it.spoken) view.announceForAccessibility(it.text) }.filterNot { it.spoken }.collectLatest {
            if (it.error) Haptics.reject(view)
            state.show(Toast(it.text, it.error))
        }
    }
}

/**
 * Trek's toast: glass, in from the top under the bar, and back up the way it came, by itself or
 * flicked. The finger moves it one to one, a flick carries it off at the finger's speed, and
 * pulled down it gives a little and springs back. While a finger is on it, it stays.
 */
@Composable
fun BoxScope.Toasts(state: ToastState, tag: String = "toast") {
    val still = reduceMotion()
    val scope = rememberCoroutineScope()
    val density = LocalDensity.current
    // How far the finger has it from its place, and how far in it is (0 gone, 1 in its place).
    val drag = remember { Animatable(0f) }
    // (One already up, in another window till now, is in its place.)
    val shown = remember { Animatable(if (state.up) 1f else 0f) }
    // The way out after a flick: at the finger's speed.
    val flicked = remember { arrayOfNulls<Pair<AnimationSpec<Float>, Float>>(1) }
    LaunchedEffect(state.count) {
        // A new toast starts in its place, wherever the finger left the last one.
        drag.snapTo(0f)
    }
    LaunchedEffect(state.up, state.count) {
        val (spec, speed) = flicked[0].takeIf { !state.up } ?: ((if (still) tween<Float>(160) else Fling.snappy(threshold = 0.001f)) to 0f)
        flicked[0] = null
        shown.animateTo(if (state.up) 1f else 0f, spec, speed)
    }
    val t = state.toast
    if (t == null || (!state.up && shown.value <= 0.001f)) return

    val c = Trek.colors
    Box(
        // Touched where its place is: the finger's way is counted on the page, not on what it moves.
        Modifier.align(Alignment.TopCenter).statusBarsPadding().padding(top = BarHeight + 4.dp, start = 24.dp, end = 24.dp)
            .pointerInput(state) {
                awaitEachGesture {
                    val down = awaitFirstDown(requireUnconsumed = false)
                    val tracker = VelocityTracker()
                    var x = 0f
                    var y = 0f
                    var holding = false
                    try { while (true) {
                        val change = awaitPointerEvent().changes.firstOrNull { it.id == down.id } ?: break
                        val moved = change.positionChange()
                        x += moved.x
                        y += moved.y
                        tracker.addPosition(change.uptimeMillis, Offset(x, y))
                        if (!change.pressed) break
                        if (!holding && x * x + y * y >= (ToastDrag.START * density.density).let { it * it }) {
                            holding = true
                            state.held = true
                        }
                        if (holding) {
                            change.consume()
                            val to = ToastDrag.offset(y / density.density)
                            scope.launch { drag.snapTo(to) }
                        }
                    } } catch (e: CancellationException) {
                        // Taken off the page under the finger: nothing holds the next one.
                        if (holding) state.held = false
                        throw e
                    }
                    if (!holding) return@awaitEachGesture
                    val moved = y / density.density
                    val v = tracker.calculateVelocity().y / density.density
                    if (ToastDrag.leaves(moved, v)) {
                        flicked[0] = if (still) tween<Float>(150) to 0f else Fling.spring(0.3, threshold = 0.001f) to -Fling.relative(-v, 80f)
                        state.dismiss()
                    } else {
                        state.held = false
                        scope.launch { drag.animateTo(0f, if (still) Fling.snappy(0.2) else Fling.spring(0.35, 0.2), if (still) 0f else v) }
                    }
                }
            },
    ) {
        Row(
            Modifier
                .graphicsLayer {
                    translationY = drag.value * density.density - if (still) 0f else (1 - shown.value) * size.height
                    alpha = shown.value.coerceIn(0f, 1f)
                }
                .glass(RoundedCornerShape(22.dp)).padding(horizontal = 16.dp, vertical = 11.dp)
                .semantics(mergeDescendants = true) {
                    liveRegion = LiveRegionMode.Polite
                    customActions = listOf(CustomAccessibilityAction("Dismiss") { state.dismiss(); true })
                }
                .testTag(tag),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Symbol(if (t.isError) R.drawable.ic_exclamationmark_circle_fill else R.drawable.ic_checkmark_circle_fill, 15f, if (t.isError) c.failed else c.done)
            Text(
                t.text, style = TrekType.inter(15f, FontWeight.Medium), color = c.text,
                maxLines = if (density.fontScale >= LARGE_TEXT) 5 else 2, overflow = TextOverflow.Ellipsis,
            )
        }
    }
}
