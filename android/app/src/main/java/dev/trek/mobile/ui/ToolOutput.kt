package dev.trek.mobile.ui

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.*
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import kotlinx.coroutines.launch

internal fun outputSize(bytes: Long): String = when {
    bytes < 1024 -> "$bytes bytes"
    bytes < 1024 * 1024 -> "${(bytes + 512) / 1024} KB"
    else -> "%.1f MB".format(java.util.Locale.US, bytes / 1048576.0)
}

internal fun Item.outputNote(served: Boolean, computer: String): String? {
    val size = output.orEmpty().toByteArray().size.toLong()
    if (output_len != null && output_len > size) {
        val ending = if (status == "running" && !interrupted) " so far." else "."
        return "The last ${outputSize(size)} of ${outputSize(output_len)}$ending"
    }
    return if (!served && size in 4093L..4096L) "The last ${outputSize(size)}. Update Trek on $computer to see the rest here." else null
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun ToolOutputRest(model: AppModel, key: String, item: Item) {
    val ui by model.ui.collectAsStateWithLifecycle()
    val host = ui.hosts.firstOrNull { it.hostId == key.substringBefore(':') && !it.isPhone } ?: return
    val served = "tool_output" in host.features
    val note = item.outputNote(served, host.name) ?: return
    val c = Trek.colors
    val scope = rememberCoroutineScope()
    val tid = key.substringAfter(':')
    val call = item.call_id ?: item.id
    key(key, call, item.output_len) {
        var whole by remember { mutableStateOf<ToolOutput?>(null) }
        var asking by remember { mutableStateOf(false) }
        var why by remember { mutableStateOf<String?>(null) }
        var show by remember { mutableStateOf(false) }
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(listOfNotNull(note, why).joinToString(" "), Modifier.weight(1f, fill = false), color = c.muted, style = TrekType.caption)
            if (asking) CircularProgressIndicator(Modifier.padding(8.dp).size(14.dp), strokeWidth = 1.dp)
            else if (served && (item.status != "running" || item.interrupted)) TextButton({
                if (whole != null) show = true
                else if (!asking) {
                    asking = true
                    why = null
                    scope.launch {
                        try {
                            val reply = model.ask(host.hostId, GetToolOutput(tid, call))
                            val result = reply.read<ToolOutput>()
                            if (reply.type != "tool_output" || result.thread_id != tid || result.call_id != call)
                                throw RequestFailed("The computer returned another call’s output.")
                            whole = result
                            show = true
                        } catch (e: RequestFailed) { why = e.message } finally { asking = false }
                    }
                }
            }) { Text("Show all", style = TrekType.footnote, fontWeight = FontWeight.SemiBold, color = c.link) }
        }
        val page = whole
        if (show && page != null) ModalBottomSheet(onDismissRequest = { show = false }, containerColor = c.window,
            sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true), dragHandle = null) {
            val lines = remember(page) { page.output.lines() }
            val bytes = remember(page) { page.output.toByteArray().size.toLong() }
            val scroll = rememberScrollState()
            Column(Modifier.fillMaxHeight(.93f).padding(16.dp)) {
                Box(Modifier.fillMaxWidth()) {
                    GlassCircle(R.drawable.ic_xmark, "Close", { show = false })
                    Text("Output", Modifier.align(Alignment.Center), color = c.text, style = TrekType.headline)
                }
                if (page.total > bytes) Text("The last ${outputSize(bytes)} of ${outputSize(page.total)}. The rest is on your computer.",
                    Modifier.padding(vertical = 12.dp), color = c.muted, style = TrekType.footnote)
                LazyColumn(Modifier.fillMaxSize().padding(top = 10.dp).horizontalScroll(scroll)) {
                    items(lines.size) { i -> Text(lines[i], style = TrekType.mono(13f), color = c.text, softWrap = false) }
                }
            }
        }
    }
}
