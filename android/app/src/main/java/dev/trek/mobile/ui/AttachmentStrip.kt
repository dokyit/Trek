package dev.trek.mobile.ui

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.wrapContentSize
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import dev.trek.mobile.R
import dev.trek.mobile.model.ComposerAttachments
import dev.trek.mobile.model.PickedFile
import dev.trek.mobile.model.Picking
import dev.trek.mobile.proto.Uploads
import dev.trek.mobile.proto.fileSizeWords
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import kotlinx.coroutines.launch

/** A tile's side in the strip. */
private val Tile = 56.dp
private val TileShape = RoundedCornerShape(12.dp)

/**
 * What's picked to go with a message, above the composer's words: photos (a tap opens them full
 * screen), videos (a frame with a play mark and its length) and files (icon, name, size), each
 * with a button to take it off. While they go up (`locked`), how far each has got, and none comes off.
 */
@Composable
fun AttachmentStrip(attached: ComposerAttachments, locked: Boolean) {
    var open by remember { mutableStateOf<Int?>(null) }
    Row(
        Modifier.horizontalScroll(rememberScrollState()).padding(top = 8.dp, start = 4.dp, end = 4.dp).testTag("attachments"),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        attached.photos.forEachIndexed { i, p ->
            key(p.id) {
                Removable(!locked, "Remove photo", { attached.photos.removeAll { it.id == p.id } }) {
                    Image(
                        p.image.asImageBitmap(), null,
                        Modifier.size(Tile).clip(TileShape).clickable(role = Role.Button, onClickLabel = "Open full screen") { open = i }
                            .semantics { contentDescription = "Attached photo" }.testTag("attached-photo"),
                        contentScale = ContentScale.Crop,
                    )
                }
            }
        }
        for (f in attached.files) {
            key(f.id) {
                Removable(!locked, if (f.video) "Remove video" else "Remove ${f.name}", {
                    attached.files.removeAll { it.id == f.id }
                    f.discard()
                }) { if (f.video) VideoTile(f) else FileTile(f) }
            }
        }
    }
    open?.let { start ->
        val photos = attached.photos.toList()
        if (start < photos.size) ImageViewer(photos.size, start, onDismiss = { open = null }) { photos.getOrNull(it)?.image }
    }
}

/**
 * Lays out `drawn` square, as it's drawn, and takes touches `touch` square around its centre: a
 * small control that's still easy to hit, with nothing moved around it. What follows it in the
 * chain is `touch` big; put the drawn size back after it (`wrapContentSize().size(drawn)`).
 */
fun Modifier.reach(drawn: Dp, touch: Dp = 48.dp): Modifier = layout { measurable, _ ->
    val t = touch.roundToPx()
    val d = drawn.roundToPx()
    val placeable = measurable.measure(Constraints.fixed(t, t))
    layout(d, d) { placeable.place((d - t) / 2, (d - t) / 2) }
}

/** A tile with its × at the top corner, beside it rather than in it: a tap there only removes. */
@Composable
private fun Removable(removable: Boolean, label: String, remove: () -> Unit, tile: @Composable () -> Unit) {
    // The × stands out past the tile's corner, into the strip's top margin and the gap after it.
    Box {
        tile()
        AnimatedVisibility(removable, Modifier.align(Alignment.TopEnd).offset(x = 8.dp, y = (-8).dp), enter = fadeIn(), exit = fadeOut()) {
            val source = remember { MutableInteractionSource() }
            Box(
                // 22dp as drawn, 48dp to touch.
                Modifier.reach(22.dp)
                    .clickable(source, indication = null, role = Role.Button, onClick = remove)
                    .semantics { contentDescription = label }.testTag("remove-attachment")
                    .wrapContentSize().size(22.dp).pressable(source, small = true),
                contentAlignment = Alignment.Center,
            ) {
                // The iPhone's xmark.circle.fill in its palette: a white cross on a dark disc.
                Box(Modifier.size(18.dp).clip(CircleShape).background(Color.Black.copy(alpha = 0.6f)), contentAlignment = Alignment.Center) {
                    Icon(painterResource(R.drawable.ic_xmark), null, tint = Color.White, modifier = Modifier.size(8.dp))
                }
            }
        }
    }
}

/** A video on its way: a frame of it, a play mark (a ring while it goes up), its length. */
@Composable
private fun VideoTile(file: PickedFile) {
    val c = Trek.colors
    Box(
        Modifier.size(Tile).clip(TileShape).background(Color.Black).border(0.5.dp, c.border, TileShape)
            // Read once, as one: not its length again from the badge.
            .clearAndSetSemantics {
                contentDescription = "Attached video, " + (file.progress?.let { "Sending, ${(it * 100).toInt()} percent" }
                    ?: listOfNotNull(file.duration?.let(Uploads::clock), fileSizeWords(file.size)).joinToString(", "))
            },
        contentAlignment = Alignment.Center,
    ) {
        val frame = file.thumbnail
        if (frame != null) {
            Image(frame.asImageBitmap(), null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
        } else {
            Box(Modifier.fillMaxSize().background(Brush.verticalGradient(listOf(Color(0xFF26262B), Color(0xFF111113)))))
        }
        val progress = file.progress
        when {
            progress != null -> {
                Box(Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.35f)))
                ProgressRing(progress.toFloat(), 26.dp, Color.White)
            }
            file.duration == null -> Box(
                Modifier.size(24.dp).clip(CircleShape).background(Color.Black.copy(alpha = 0.45f)), contentAlignment = Alignment.Center,
            ) { Icon(painterResource(R.drawable.ic_play_fill), null, tint = Color.White, modifier = Modifier.size(sym(11f))) }
            else -> Row(
                Modifier.align(Alignment.BottomCenter).padding(bottom = 4.dp).clip(CircleShape).background(Color.Black.copy(alpha = 0.55f))
                    .padding(horizontal = 5.dp, vertical = 1.5.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(2.dp),
            ) {
                Icon(painterResource(R.drawable.ic_play_fill), null, tint = Color.White, modifier = Modifier.size(sym(7f)))
                Text(Uploads.clock(file.duration), style = TrekType.inter(10f, FontWeight.SemiBold).copy(fontFeatureSettings = TrekType.tabular), color = Color.White)
            }
        }
    }
}

/** A file on its way: its icon (a ring while it goes up), name and size. */
@Composable
private fun FileTile(file: PickedFile) {
    val c = Trek.colors
    Row(
        Modifier.height(Tile).clip(TileShape).background(c.text.copy(alpha = 0.05f)).border(0.5.dp, c.border, TileShape)
            .padding(start = 10.dp, end = 14.dp)
            // Read once, as one: not "N% sent" again from its line.
            .clearAndSetSemantics {
                contentDescription = "Attached file ${file.name}, " + (file.progress?.let { "Sending, ${(it * 100).toInt()} percent" } ?: fileSizeWords(file.size))
            },
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(9.dp),
    ) {
        Box(Modifier.size(26.dp), contentAlignment = Alignment.Center) {
            val progress = file.progress
            if (progress != null) ProgressRing(progress.toFloat(), 24.dp, c.text)
            else Icon(painterResource(R.drawable.ic_doc_text), null, tint = c.muted, modifier = Modifier.size(24.dp))
        }
        Column(Modifier.widthIn(max = 150.dp), verticalArrangement = Arrangement.spacedBy(1.dp)) {
            Text(file.name, style = TrekType.inter(13f, FontWeight.SemiBold), color = c.text, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
            Text(
                file.progress?.let { "${(it * 100).toInt()}% sent" } ?: fileSizeWords(file.size),
                style = TrekType.inter(11f).copy(fontFeatureSettings = TrekType.tabular), color = c.muted, maxLines = 1,
            )
        }
    }
}

/** How far something has got: a faint track and the part done, from the top, clockwise. */
@Composable
private fun ProgressRing(fraction: Float, size: androidx.compose.ui.unit.Dp, on: Color) {
    Canvas(Modifier.size(size).semantics { contentDescription = "Sending" }) {
        val w = 2.5.dp.toPx()
        val inset = w / 2
        val arc = Size(this.size.width - w, this.size.height - w)
        drawArc(on.copy(alpha = 0.25f), 0f, 360f, false, Offset(inset, inset), arc, style = Stroke(w))
        drawArc(on, -90f, 360f * fraction.coerceIn(0f, 1f), false, Offset(inset, inset), arc, style = Stroke(w, cap = StrokeCap.Round))
    }
}

/** The composer's +. */
@Composable
fun AttachButton(attached: ComposerAttachments, uploads: Boolean, enabled: Boolean, onNotice: (String) -> Unit, onGlass: Boolean = false) =
    AttachPicker(attached, uploads, onNotice) { pick ->
        val source = remember { MutableInteractionSource() }
        Box(
            Modifier.size(44.dp).pressable(source, small = true).then(if (onGlass) Modifier else Modifier.glass())
                .clickable(source, indication = null, role = Role.Button, enabled = enabled, onClick = pick)
                .semantics { contentDescription = attachWords(uploads) }.testTag("attach"),
            contentAlignment = Alignment.Center,
        ) { Icon(painterResource(R.drawable.ic_plus), null, tint = Trek.colors.text, modifier = Modifier.size(sym(17f))) }
    }

/** What a button that attaches is called. */
internal fun attachWords(uploads: Boolean) = if (uploads) "Attach" else "Add photos"

/**
 * What [button] offers when it's pressed: photos and videos from the photo picker, files from the document
 * picker. Without a computer that takes files (`uploads`), the photo picker alone, photos only.
 * Neither needs a storage permission.
 */
@Composable
fun AttachPicker(attached: ComposerAttachments, uploads: Boolean, onNotice: (String) -> Unit, button: @Composable (pick: () -> Unit) -> Unit) {
    val c = Trek.colors
    // The app's, as the picks outlive the screen.
    val context = LocalContext.current.applicationContext
    val scope = Picking.scope
    var menu by remember { mutableStateOf(false) }
    val media = rememberLauncherForActivityResult(ActivityResultContracts.PickMultipleVisualMedia(Uploads.PICK_LIMIT)) { uris ->
        if (uris.isEmpty()) return@rememberLauncherForActivityResult
        scope.launch {
            val (photos, videos) = Picking.media(context, uris, onNotice)
            attached.photos.addAll(photos)
            attached.files.addAll(videos)
        }
    }
    val documents = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris ->
        if (uris.isEmpty()) return@rememberLauncherForActivityResult
        scope.launch { attached.files.addAll(Picking.files(context, uris, onNotice)) }
    }
    fun pickMedia() = media.launch(
        PickVisualMediaRequest(if (uploads) ActivityResultContracts.PickVisualMedia.ImageAndVideo else ActivityResultContracts.PickVisualMedia.ImageOnly),
    )
    Box {
        button { if (uploads) menu = true else pickMedia() }
        DropdownMenu(menu, { menu = false }, shape = RoundedCornerShape(16.dp), containerColor = c.raised) {
            // Files over Photos & Videos, as the iPhone's menu reads opening upwards from the +.
            DropdownMenuItem(
                text = { Text("Files", style = TrekType.body, color = c.text) },
                leadingIcon = { Icon(painterResource(R.drawable.ic_folder), null, tint = c.text, modifier = Modifier.requiredSize(sym(17f))) },
                onClick = { menu = false; documents.launch(arrayOf("*/*")) },
                modifier = Modifier.testTag("attach-files"),
            )
            DropdownMenuItem(
                text = { Text("Photos & Videos", style = TrekType.body, color = c.text) },
                leadingIcon = { Icon(painterResource(R.drawable.ic_photo_on_rectangle), null, tint = c.text, modifier = Modifier.requiredSize(sym(17f, 1.24f))) },
                onClick = { menu = false; pickMedia() },
                modifier = Modifier.testTag("attach-media"),
            )
        }
    }
}
