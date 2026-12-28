package dev.trek.mobile.ui

import dev.trek.mobile.model.MessageText
import android.graphics.Bitmap
import androidx.compose.animation.Crossfade
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.gestures.rememberTransformableState
import androidx.compose.foundation.gestures.transformable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import dev.trek.mobile.R
import dev.trek.mobile.model.LongText
import dev.trek.mobile.proto.Item
import dev.trek.mobile.proto.MessageFiles
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType

/**
 * Where a thread's messages' images come from: the computer (feature `attachment`), image `index`
 * of message `itemId` at most `maxPx` wide. `long` says what of a long screenshot comes: its
 * `top` (for a tile) or the `whole` of it (for the viewer). Null where the computer doesn't send them.
 */
fun interface MessagePictures {
    suspend fun load(itemId: String, index: Int, maxPx: Int, long: String): Bitmap?
}

/** The pictures of the thread on screen; a transcript shown elsewhere has none. */
val LocalMessagePictures = staticCompositionLocalOf<MessagePictures?> { null }

/**
 * A message the user sent, as Trek on iPhone draws it: its images and words in a bubble at the
 * right, and the files it ends with (`@/…/uploads/…`) by name under it, not as paths in it.
 */
@Composable
fun UserMessage(item: Item) {
    // As written: what Trek added for the agent (a consult, a restatement) is a line under it.
    val parts = remember(item.text) { MessageText.of(item.text.orEmpty()) }
    val (said, files) = remember(parts.said) { MessageFiles.split(parts.said) }
    val images = item.images ?: 0
    Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.End, verticalArrangement = Arrangement.spacedBy(4.dp)) {
        parts.quotes.forEach { quote ->
            Text(
                "“$quote”", color = Trek.colors.text, style = TrekType.inter(14f, FontWeight.Medium),
                maxLines = 2, overflow = TextOverflow.Ellipsis,
                modifier = Modifier.padding(start = 48.dp).border(0.5.dp, Trek.colors.border, RoundedCornerShape(Trek.corner(10f)))
                    .padding(horizontal = 10.dp, vertical = 6.dp),
            )
        }
        if (said.isNotEmpty() || images > 0 || (files.isEmpty() && parts.quotes.isEmpty())) UserBubble(said, images, item.id)
        if (files.isNotEmpty()) MessageFileChips(files)
    }
}

@Composable
private fun UserBubble(text: String, images: Int, itemId: String) {
    val c = Trek.colors
    val pictures = LocalMessagePictures.current
    val shape = RoundedCornerShape(Trek.corner(18f))
    Row(Modifier.fillMaxWidth().padding(start = 48.dp), horizontalArrangement = Arrangement.End) {
        Column(
            Modifier.clip(shape).background(c.surface).border(0.5.dp, c.border, shape).padding(horizontal = 15.dp, vertical = 11.dp),
            horizontalAlignment = Alignment.End, verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            if (images > 0 && pictures != null) {
                MessageImages(itemId, images, pictures)
            } else if (images > 0) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
                    Icon(painterResource(R.drawable.ic_photo), null, tint = c.muted, modifier = Modifier.size(sym(12f)))
                    Text("$images image${if (images == 1) "" else "s"}", style = TrekType.caption, color = c.muted)
                }
            }
            // A pasted log or crash report: its start, and the whole of it a tap away.
            val start = remember(text) { LongText.preview(text) }
            if (text.isNotEmpty()) Text(start ?: text, color = c.text, style = TrekType.inter(16f, extraLine = 2f))
            if (start != null) ShowAll(text)
        }
    }
}

/**
 * A picture too tall to read whole fitted in the screen: a page's full-length screenshot, not a
 * phone's screen (more than 2.6 times as tall as it's wide, and 240 pixels across at least), as
 * the iPhone and the computer tell one.
 */
fun isLongPicture(width: Int, height: Int): Boolean = width >= 240 && height > width * 2.6f

/** A tile's side: one large, a few side by side, and four that still fit the bubble. */
fun messageImageSide(count: Int): Dp = when (count) {
    1 -> 168.dp
    2, 3 -> 76.dp
    else -> 66.dp
}

/** A message's images as square thumbnails; a tap opens them full screen. Up to four, the fourth saying how many more. */
@Composable
private fun MessageImages(itemId: String, count: Int, pictures: MessagePictures) {
    val shown = minOf(count, 4)
    val side = messageImageSide(count)
    var open by remember(itemId) { mutableStateOf<Int?>(null) }
    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        for (i in 0 until shown) {
            val shape = RoundedCornerShape(10.dp)
            Box(
                Modifier.size(side).clip(shape).clickable(role = Role.Button, onClickLabel = "Open full screen") { open = i }
                    .semantics { contentDescription = "Image ${i + 1} of $count" }.testTag("message-image"),
            ) {
                Thumbnail(side) { pictures.load(itemId, i, 480, "top") }
                if (i == shown - 1 && count > shown) {
                    Box(Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.45f)), contentAlignment = Alignment.Center) {
                        Text("+${count - shown + 1}", style = TrekType.headline.copy(fontFeatureSettings = TrekType.tabular), color = Color.White)
                    }
                }
            }
        }
    }
    open?.let { start ->
        ImageViewer(count, start, onDismiss = { open = null }) { i -> pictures.load(itemId, i, 2048, "whole") }
    }
}

/** One image, square: a soft square while it comes, a photo mark if it can't. */
@Composable
private fun Thumbnail(side: Dp, load: suspend () -> Bitmap?) {
    val c = Trek.colors
    val image by produceState<Result<Bitmap?>?>(null) { value = Result.success(load()) }
    Box(Modifier.size(side).background(c.text.copy(alpha = 0.06f)), contentAlignment = Alignment.Center) {
        Crossfade(image, label = "thumbnail") { got ->
            val b = got?.getOrNull()
            when {
                b != null -> Image(
                    b.asImageBitmap(), null, Modifier.size(side), contentScale = ContentScale.Crop,
                    // A long one's top: its middle says nothing.
                    alignment = if (isLongPicture(b.width, b.height)) Alignment.TopCenter else Alignment.Center,
                )
                got != null -> Icon(painterResource(R.drawable.ic_photo), null, tint = c.muted, modifier = Modifier.size(sym(17f)))
                else -> CircularProgressIndicator(Modifier.size(16.dp), color = c.muted, strokeWidth = 1.5.dp)
            }
        }
    }
}

/** Images full screen, on black, one at a time: swipe between them, pinch to zoom, × to close.
 *  `first`: what's already here of an image (its thumbnail), shown until `load` brings it sharp. */
@Composable
fun ImageViewer(count: Int, start: Int, onDismiss: () -> Unit, first: (Int) -> Bitmap? = { null }, load: suspend (Int) -> Bitmap?) {
    Dialog(onDismiss, DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) {
        Box(Modifier.fillMaxSize().background(Color.Black).testTag("image-viewer")) {
            val pager = rememberPagerState(start) { count }
            HorizontalPager(pager, Modifier.fillMaxSize()) { page ->
                val image by produceState<Result<Bitmap?>?>(null, page) { value = Result.success(load(page)) }
                var zoom by remember { mutableFloatStateOf(1f) }
                var pan by remember { mutableStateOf(androidx.compose.ui.geometry.Offset.Zero) }
                // Pinch zooms; a drag pans only a zoomed image, so at its size a swipe turns the page.
                val gestures = rememberTransformableState { z, p, _ ->
                    zoom = (zoom * z).coerceIn(1f, 5f)
                    pan = if (zoom == 1f) androidx.compose.ui.geometry.Offset.Zero else pan + p * zoom
                }
                LaunchedEffect(pager.currentPage) { if (pager.currentPage != page) { zoom = 1f; pan = androidx.compose.ui.geometry.Offset.Zero } }
                Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                    val b = image?.getOrNull() ?: if (image == null) remember(page) { first(page) } else null
                    when {
                        // A page's full-length screenshot: as wide as the screen, scrolled down, as on the iPhone.
                        b != null && isLongPicture(b.width, b.height) -> Box(
                            Modifier.fillMaxSize().verticalScroll(rememberScrollState()),
                            contentAlignment = Alignment.TopCenter,
                        ) {
                            Image(
                                b.asImageBitmap(), "Image ${page + 1} of $count",
                                Modifier.statusBarsPadding().padding(top = 56.dp).fillMaxWidth().aspectRatio(b.width.toFloat() / b.height),
                                contentScale = ContentScale.FillWidth,
                            )
                        }
                        b != null -> Image(
                            b.asImageBitmap(), "Image ${page + 1} of $count",
                            Modifier.fillMaxSize()
                                .transformable(gestures, canPan = { zoom > 1f })
                                .graphicsLayer { scaleX = zoom; scaleY = zoom; translationX = pan.x; translationY = pan.y },
                            contentScale = ContentScale.Fit,
                        )
                        image != null -> Icon(painterResource(R.drawable.ic_photo), null, tint = Color.White.copy(alpha = 0.6f), modifier = Modifier.size(sym(28f)))
                        else -> CircularProgressIndicator(Modifier.size(24.dp), color = Color.White, strokeWidth = 2.dp)
                    }
                }
            }
            val source = remember { MutableInteractionSource() }
            Box(
                Modifier.statusBarsPadding().padding(start = 16.dp, top = 8.dp).size(40.dp).pressable(source, small = true)
                    .clip(CircleShape).background(Color(0xFF111113)).border(0.5.dp, Color.White.copy(alpha = 0.12f), CircleShape)
                    .clickable(source, indication = null, role = Role.Button, onClick = onDismiss)
                    .semantics { contentDescription = "Close" }.testTag("close-viewer"),
                contentAlignment = Alignment.Center,
            ) { Icon(painterResource(R.drawable.ic_xmark), null, tint = Color.White, modifier = Modifier.size(sym(15f))) }
        }
    }
}

/** The files a message ends with, under its bubble, by name, as the bubble's own text would only show a long path. */
@Composable
fun MessageFileChips(paths: List<String>) {
    val c = Trek.colors
    Column(Modifier.fillMaxWidth().padding(start = 48.dp), horizontalAlignment = Alignment.End, verticalArrangement = Arrangement.spacedBy(6.dp)) {
        for (path in paths) {
            val name = MessageFiles.displayName(path)
            Row(
                Modifier.clip(CircleShape).background(c.surface).border(0.5.dp, c.border, CircleShape)
                    .padding(horizontal = 11.dp, vertical = 7.dp)
                    .semantics(mergeDescendants = true) { contentDescription = "Attached file $name" }.testTag("file-chip"),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Icon(painterResource(R.drawable.ic_doc_text), null, tint = c.muted, modifier = Modifier.size(18.dp))
                Text(name, style = TrekType.inter(13f, FontWeight.Medium), color = c.text, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
            }
        }
    }
}
