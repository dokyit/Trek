package dev.trek.mobile.ui

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.pdf.PdfRenderer
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.webkit.MimeTypeMap
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.rememberTransformableState
import androidx.compose.foundation.gestures.transformable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.core.content.FileProvider
import dev.trek.mobile.R
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import java.io.File
import kotlin.math.min
import kotlin.math.roundToInt
import kotlin.math.sqrt
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

private sealed interface FilePhase {
    data object Idle : FilePhase
    data object Loading : FilePhase
    data object OnComputer : FilePhase
    data class Large(val total: Long) : FilePhase
    data object Failed : FilePhase
}

/**
 * A file a note links on a line of its own, as a card: a PDF's first page with its name and page
 * count (a tap reads it full screen), a video's poster (a tap plays it), anything else a chip that
 * opens in an app that reads it. The file comes from the computer a piece at a time into the
 * phone's cache; a PDF or a video small enough comes as the card appears. Once here it opens
 * without the computer.
 */
@Composable
fun NoteFileCard(file: NoteFileRef) {
    if (file.kind == NoteFileRef.Kind.VIDEO) {
        var playing by remember { mutableStateOf<Uri?>(null) }
        LocalVideoCard(MediaLink(file.name, file.path)) { playing = Uri.fromFile(it) }
        playing?.let { VideoPlayer(it, file.label) { playing = null } }
        return
    }
    val c = Trek.colors
    val context = LocalContext.current
    val media = LocalThreadMedia.current
    val cache = context.cacheDir
    val scope = rememberCoroutineScope()
    val pdf = file.kind == NoteFileRef.Kind.PDF
    var here by remember(file.path) { mutableStateOf<File?>(null) }
    var page by remember(file.path) { mutableStateOf<Pair<ImageBitmap, Int>?>(null) }
    var phase by remember(file.path) { mutableStateOf<FilePhase>(FilePhase.Idle) }
    var openWhenHere by remember(file.path) { mutableStateOf(false) }
    var reading by remember { mutableStateOf<File?>(null) }
    val key = media?.let { ThreadFiles.key(it, file.path) }
    val progress = if (phase == FilePhase.Loading) key?.let { ThreadFiles.progress[it] } ?: 0f else null
    val size = here?.length() ?: key?.let { ThreadFiles.sizes[it] }

    fun open(f: File) { if (pdf) reading = f else openElsewhere(context, f, file.label) }
    suspend fun take(outcome: FileOutcome) {
        when (outcome) {
            is FileOutcome.Here -> {
                if (pdf) page = PdfPages.first(outcome.file)
                here = outcome.file
                phase = FilePhase.Idle
                if (openWhenHere) open(outcome.file)
            }
            is FileOutcome.Large -> { phase = FilePhase.Large(outcome.total); return }
            is FileOutcome.Failed -> phase = FilePhase.Failed
            FileOutcome.OnComputer -> phase = FilePhase.OnComputer
        }
        openWhenHere = false
    }
    LaunchedEffect(file.path, media?.key, media?.served) {
        if (media == null) { phase = FilePhase.OnComputer; return@LaunchedEffect }
        ThreadFiles.cached(cache, media, file.path)?.let { return@LaunchedEffect take(FileOutcome.Here(it)) }
        if (!media.served) { phase = FilePhase.OnComputer; return@LaunchedEffect }
        // A page to show: fetched now when it's not too big.
        if (!pdf) { phase = FilePhase.Idle; return@LaunchedEffect }
        phase = FilePhase.Loading
        take(ThreadFiles.fetch(cache, media, file.path, upTo = ThreadFiles.AUTO_LIMIT))
    }
    val away = here == null && phase == FilePhase.OnComputer
    fun tap() {
        here?.let { return open(it) }
        if (media == null || phase == FilePhase.Loading || away) return
        openWhenHere = true
        phase = FilePhase.Loading
        scope.launch { take(ThreadFiles.fetch(cache, media, file.path)) }
    }

    val kind = if (pdf) "PDF" else file.ext.uppercase().ifEmpty { "File" }
    val caption = when (val p = phase) {
        FilePhase.OnComputer -> "On your computer"
        FilePhase.Failed -> "Couldn't load it. Tap to try again."
        is FilePhase.Large -> "$kind · ${bytes(p.total)} · Tap to download"
        FilePhase.Loading -> listOfNotNull(kind, size?.let { bytes(it) }, "Downloading…").joinToString(" · ")
        FilePhase.Idle -> listOfNotNull(
            kind, page?.second?.let { if (it == 1) "1 page" else "$it pages" }, size?.let { bytes(it) },
            if (here == null && !pdf) "Tap to open" else null,
        ).joinToString(" · ")
    }
    val shape = RoundedCornerShape(if (pdf) 14.dp else 12.dp)
    Row(
        Modifier.fillMaxWidth().clip(shape).background(c.text.copy(alpha = 0.04f)).border(0.5.dp, c.border, shape)
            .clickable(enabled = !away, role = Role.Button) { tap() }
            .clearAndSetSemantics {
                contentDescription = file.label
                stateDescription = caption
                role = Role.Button
                if (!away) onClick("Open it") { tap(); true }
            }
            .then(if (pdf) Modifier.padding(12.dp) else Modifier.padding(horizontal = 14.dp, vertical = 11.dp)).testTag("note-file"),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(if (pdf) 14.dp else 12.dp),
    ) {
        if (pdf) Box(Modifier.size(78.dp, 104.dp), contentAlignment = Alignment.Center) {
            val sheet = RoundedCornerShape(4.dp)
            val first = page?.first
            if (first != null) Image(
                first, null,
                Modifier.aspectRatio(first.width.toFloat() / first.height, matchHeightConstraintsFirst = first.width * 104 < first.height * 78)
                    .shadow(3.dp, sheet).background(Color.White).border(0.5.dp, c.border, sheet),
            )
            else Box(Modifier.fillMaxSize().clip(sheet).background(c.text.copy(alpha = 0.06f)), contentAlignment = Alignment.Center) { FileBadge(file.path, 26.dp) }
            if (progress != null) DownloadRing(progress, 34.dp, c.text)
        } else FileBadge(file.path, 26.dp, Modifier.alpha(if (away) 0.5f else 1f))
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
            Text(
                file.label, style = TrekType.subheadline.copy(fontWeight = FontWeight.SemiBold), color = if (away) c.muted else c.text,
                maxLines = 2, overflow = TextOverflow.Ellipsis,
            )
            Text(
                caption, style = TrekType.footnote.copy(fontFeatureSettings = TrekType.tabular), color = if (phase == FilePhase.Failed) c.failed else c.muted,
                maxLines = 2, overflow = TextOverflow.Ellipsis,
            )
        }
        if (!pdf) when {
            progress != null -> DownloadRing(progress, 22.dp, c.text)
            here == null && !away -> Symbol(if (phase == FilePhase.Failed) TrekSymbol.retry else R.drawable.ic_arrow_down_circle, 17f, c.muted)
        }
    }
    reading?.let { PdfReader(it, file.label) { reading = null } }
}

/** Where a PDF is closed: after its page, wherever its screen has gone. */
private val closing = CoroutineScope(SupervisorJob() + Dispatchers.IO)

/** A PDF's pages as pictures. The renderer draws one at a time. */
private class PdfPages(file: File) : AutoCloseable {
    private val descriptor = ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_READ_ONLY)
    private val renderer = try { PdfRenderer(descriptor) } catch (e: Exception) { descriptor.close(); throw e }
    private val turn = Mutex()
    private var closed = false
    val count: Int = renderer.pageCount

    /** Each page's width over its height. */
    val shapes: List<Float> = (0 until count).map { i -> renderer.openPage(i).use { it.width.toFloat() / it.height.coerceAtLeast(1) } }

    suspend fun page(i: Int, width: Int): ImageBitmap? = withContext(Dispatchers.IO) {
        turn.withLock {
            if (closed) return@withLock null
            runCatching {
                renderer.openPage(i).use { p ->
                    // No more than Android draws at once, whatever the page's shape.
                    val tall = width / shapes[i]
                    val fit = min(1f, sqrt(MOST_PIXELS / (width * tall)))
                    val b = Bitmap.createBitmap((width * fit).roundToInt().coerceAtLeast(1), (tall * fit).roundToInt().coerceAtLeast(1), Bitmap.Config.ARGB_8888)
                    b.eraseColor(android.graphics.Color.WHITE)
                    p.render(b, null, null, PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY)
                    b.asImageBitmap()
                }
            }.getOrNull()
        }
    }

    override fun close() {
        // After a page being drawn, never under it.
        closing.launch { turn.withLock { if (!closed) { closed = true; renderer.close(); descriptor.close() } } }
    }

    companion object {
        private const val MOST_PIXELS = 16_000_000f

        /** A PDF's first page and how many it has; null for one that can't be read. */
        suspend fun first(file: File): Pair<ImageBitmap, Int>? = withContext(Dispatchers.IO) {
            runCatching { PdfPages(file).use { p -> p.page(0, 360)?.let { it to p.count } } }.getOrNull()
        }
    }
}

/** A PDF full screen: pages one under another, pinch to zoom, share at the top. */
@Composable
private fun PdfReader(file: File, title: String, onClose: () -> Unit) = Dialog(onClose, DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) {
    val c = Trek.colors
    val context = LocalContext.current
    val pages by produceState<Result<PdfPages>?>(null, file) { value = withContext(Dispatchers.IO) { runCatching { PdfPages(file) } } }
    // By its own name: read at the end, `pages` is already the next one.
    val held = pages
    DisposableEffect(held) { onDispose { held?.getOrNull()?.close() } }
    var zoom by remember { mutableFloatStateOf(1f) }
    val sideways = rememberScrollState()
    val pinch = rememberTransformableState { z, _, _ -> zoom = (zoom * z).coerceIn(1f, 4f) }
    val ground = if (c.dark) Color(0xFF1C1C1E) else Color(0xFFF2F2F7)
    val top = WindowInsets.statusBars.asPaddingValues().calculateTopPadding() + BarHeight
    val bottom = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
    Box(Modifier.fillMaxSize().background(ground).testTag("pdf-reader")) {
        val doc = pages?.getOrNull()
        if (doc != null) BoxWithConstraints(Modifier.fillMaxSize().transformable(pinch, canPan = { false })) {
            val wide = maxWidth * zoom
            // As sharp as the zoom asks, in steps, so a pinch doesn't draw every page anew at each move.
            val px = with(LocalDensity.current) { (maxWidth.toPx() * if (zoom > 2f) 3f else if (zoom > 1.2f) 2f else 1f).roundToInt() }.coerceAtMost(4096)
            LazyColumn(
                Modifier.fillMaxHeight().horizontalScroll(sideways).width(wide),
                contentPadding = PaddingValues(top = top + 8.dp, bottom = bottom + 8.dp), verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                items(doc.count) { i ->
                    val drawn by produceState<ImageBitmap?>(null, i, px) { doc.page(i, px)?.let { value = it } }
                    Box(Modifier.padding(horizontal = 8.dp).fillMaxWidth().aspectRatio(doc.shapes[i]).background(Color.White)) {
                        drawn?.let { Image(it, "Page ${i + 1} of ${doc.count}", Modifier.fillMaxSize()) }
                    }
                }
            }
        }
        else if (pages != null) Text("That PDF can't be read here.", style = TrekType.body, color = c.muted, modifier = Modifier.align(Alignment.Center))
        TopGround(
            under = true, title = title, showTitle = true, ground = ground,
            leading = { GlassCircle(R.drawable.ic_xmark, "Done", onClose) },
            trailing = { GlassCircle(R.drawable.ic_square_and_arrow_up, "Share", { share(context, file, title) }, factor = 1.21f) },
        )
    }
}

private fun handed(context: Context, file: File, label: String): Pair<Uri, String> {
    val type = MimeTypeMap.getSingleton().getMimeTypeFromExtension(file.extension.lowercase()) ?: "application/octet-stream"
    // Under its own name: here it's kept under a hash.
    val named = if (label.substringAfterLast('.', "").equals(file.extension, ignoreCase = true) || file.extension.isEmpty()) label else "$label.${file.extension}"
    return FileProvider.getUriForFile(context, "${context.packageName}.files", file, named) to type
}

private fun share(context: Context, file: File, label: String) {
    val (uri, type) = handed(context, file, label)
    val send = Intent(Intent.ACTION_SEND).setType(type).putExtra(Intent.EXTRA_STREAM, uri).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    send.clipData = android.content.ClipData.newRawUri(label, uri)
    context.startActivity(Intent.createChooser(send, null))
}

/** Opens a file in an app that reads it; where there's none, offers to share it. */
private fun openElsewhere(context: Context, file: File, label: String) {
    val (uri, type) = handed(context, file, label)
    try {
        context.startActivity(Intent(Intent.ACTION_VIEW).setDataAndType(uri, type).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION))
    } catch (e: ActivityNotFoundException) {
        share(context, file, label)
    }
}
