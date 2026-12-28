package dev.trek.mobile.ui.integrations

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.*
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.trek.mobile.R
import dev.trek.mobile.model.*
import dev.trek.mobile.proto.*
import dev.trek.mobile.ui.*
import dev.trek.mobile.ui.form.Confirm
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import kotlinx.coroutines.delay
import android.graphics.BitmapFactory
import dev.trek.mobile.ui.form.SwipeAction
import dev.trek.mobile.ui.form.Swipeable

private val pictures = object : android.util.LruCache<String, android.graphics.Bitmap>(12 * 1024 * 1024) {
    override fun sizeOf(key: String, value: android.graphics.Bitmap) = value.byteCount
}

@Composable
internal fun Character(model: AppModel, host: String, bot: BotRow, size: Int, large: Boolean = false) {
    val look = bot.look
    if (look == null || look.character !in BotLook.characters) {
        BotAvatar(model, host, bot.avatar, bot = bot.id, name = bot.name, size = size.dp)
        return
    }
    val still = reduceMotion()
    val pose = when (look.mood) {
        "working" -> "busy"
        "alert" -> "needs-you"
        "resting" -> "asleep"
        "thinking", "happy", "sad" -> look.mood
        else -> if (bot.unread > 0) "delivering" else "open"
    }
    var eyes by remember(bot.id, pose) { mutableStateOf("open") }
    if (pose == "open" && !still) WhileShown(bot.id) {
        delay(2400L + (bot.id.hashCode() and 1023))
        while (true) {
            eyes = "blink"; delay(125); eyes = "open"; delay(3500)
            eyes = "left"; delay(650); eyes = "open"; delay(3400)
            eyes = "right"; delay(650); eyes = "open"; delay(2400)
        }
    }
    val frame = if (pose == "open" && !still) eyes else pose
    val path = "bots/${look.character}-${if (look.dressed) "dressed" else "plain"}-$frame.webp"
    val assets = LocalContext.current.assets
    val image = remember(path) {
        (pictures.get(path) ?: assets.open(path).use { BitmapFactory.decodeStream(it) }.also { pictures.put(path, it) }).asImageBitmap()
    }
    val breath = remember { mutableFloatStateOf(0f) }
    val wave = remember { androidx.compose.animation.core.Animatable(0f) }
    if (large && !still) {
        LaunchedEffect(bot.id) {
            while (true) androidx.compose.animation.core.withInfiniteAnimationFrameMillis {
                breath.floatValue = Breath.level(Breath.now() / 2)
            }
        }
        LaunchedEffect(pose) {
            wave.snapTo(0f)
            if (pose == "needs-you") for (turn in listOf(-6f, 5f, -3f, 0f))
                wave.animateTo(turn, androidx.compose.animation.core.tween(150))
        }
    }
    Image(image, null, Modifier.size(size.dp).graphicsLayer {
        transformOrigin = TransformOrigin(.5f, .984375f)
        val fit = when (look.character) { "fox" -> 1.1f; "yeti" -> 1.03f; "axolotl" -> .93f; else -> 1f }
        scaleX = fit
        scaleY = fit
        if (!still && large) {
            scaleY *= 1f + breath.floatValue * .015f
            scaleX *= 1f - breath.floatValue * .006f
            rotationZ = wave.value
        }
    })
}

/** A radial shadow, flattened about its centre just above the character’s feet. */
@Composable
internal fun Modifier.botGround(width: Float): Modifier {
    val ink = Trek.colors.text
    return drawBehind {
        val radius = width.dp.toPx() / 2
        val feet = Offset(size.width / 2, size.height - radius * .06f)
        scale(1f, .16f, feet) {
            drawCircle(Brush.radialGradient(listOf(ink.copy(alpha = .14f), ink.copy(alpha = 0f)), feet, radius), radius, feet)
        }
    }
}

@Composable
internal fun BotLine(bot: BotRow, now: Long, center: Boolean = false, standing: Boolean = false) {
    val c = Trek.colors
    val (state, detail) = bot.line(now, standing)
    Text(buildAnnotatedString {
        if (state != null) withStyle(SpanStyle(color = if (bot.state == BotState.connected) c.text else bot.state.tint(c),
                fontWeight = FontWeight.SemiBold)) { append(state) }
        if (!detail.isNullOrEmpty()) {
            if (state != null) append(" · ")
            append(detail)
        }
    }, color = if (bot.unread > 0) c.text else c.muted, style = TrekType.inter(15f),
        maxLines = if (standing) Int.MAX_VALUE else if (center || TrekType.scale >= 1.35f) 3 else 2, overflow = TextOverflow.Ellipsis,
        textAlign = if (center) TextAlign.Center else TextAlign.Start)
}

@Composable
internal fun NewBotButton(nav: Nav, host: String) {
    Row(Modifier.toolbarGlass().clickable { nav.push(place(Places.BOT_NEW, host)) }.padding(horizontal = 15.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically) {
        Icon(painterResource(R.drawable.ic_plus), null, tint = Trek.colors.text, modifier = Modifier.size(16.dp))
        Text("New bot", Modifier.padding(start = 5.dp), style = TrekType.inter(15f, FontWeight.Medium), color = Trek.colors.text)
    }
}

@Composable
internal fun BotOffline(model: AppModel, host: HostUi) {
    if (!host.connected) Row(Modifier.fillMaxWidth().padding(16.dp), verticalAlignment = Alignment.CenterVertically) {
        Text("${host.name} is offline", Modifier.weight(1f), color = Trek.colors.muted, style = TrekType.body)
        GlassWord("Try now", { model.retry(host.hostId) })
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
fun BotHome(model: AppModel, nav: Nav, host: HostUi, list: BotsList) {
    val id = host.hostId
    val state = model.integrations(id)
    val bots = remember(list) { list.bots.chatOrder() }
    val c = Trek.colors
    var now by remember { mutableLongStateOf(System.currentTimeMillis()) }
    var removing by remember { mutableStateOf<BotRow?>(null) }
    var page by rememberSaveable { mutableStateOf<String?>(null) }
    val big = TrekType.scale >= 1.35f
    WhileShown(id, host.connected) {
        while (true) {
            delay(5000)
            now = System.currentTimeMillis()
            if (host.connected && state.bots.value.value?.moving != true) state.loadBots()
        }
    }
    fun open(b: BotRow) = nav.push(place(Places.BOT_CHAT, id, b.id))
    fun toggle(b: BotRow) = state.startOrSay(model, "bot-${b.id}") {
        state.act(if (b.on) BotAction.Pause(b.id) else BotAction.Resume(b.id))
    }
    if (bots.size == 1 && list.muse == null) {
        LaunchedEffect(id, bots.single().id) {
            nav.pop()
            nav.push(place(Places.BOT_CHAT, id, bots.single().id, "only"))
        }
        return
    }
    Column(Modifier.fillMaxSize().background(c.window).statusBarsPadding()) {
        BoxWithConstraints(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 6.dp)) {
            val add = bots.isNotEmpty() && !big
            val besideBack = add && (TrekType.scale >= 1.2f || maxWidth < 340.dp)
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                GlassCircle(R.drawable.ic_chevron_left, "Back", nav::pop)
                // At larger sizes the subtitle can use the space right up to the back button.
                val inset = if (add && !besideBack) 64.dp else 0.dp
                Column(Modifier.weight(1f).padding(start = inset).padding(horizontal = 8.dp),
                    horizontalAlignment = if (besideBack) Alignment.Start else Alignment.CenterHorizontally) {
                    Text("Bots", style = TrekType.headline, color = c.text)
                    Text(host.name, style = TrekType.caption, color = c.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                if (add) NewBotButton(nav, id) else Spacer(Modifier.width(44.dp))
            }
        }
        BotOffline(model, host)
        LazyColumn(Modifier.fillMaxSize().testTag("bot-list"), contentPadding = PaddingValues(
            start = 16.dp, end = 18.dp, bottom = LocalBottomBars.current.openRoom + 48.dp)) {
            if (big && bots.isNotEmpty()) item { NewBotButton(nav, id) }
            if (bots.isEmpty()) item {
                Column(Modifier.fillMaxWidth().padding(top = 56.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                    Box(Modifier.botGround(320f), contentAlignment = Alignment.BottomCenter) {
                        @Composable fun line(animals: List<Pair<String, Int>>, overlap: Int, bottom: Int) {
                            Row(Modifier.padding(bottom = bottom.dp), horizontalArrangement = Arrangement.spacedBy((-overlap).dp),
                                verticalAlignment = Alignment.Bottom) {
                                for ((animal, size) in animals) Character(model, id,
                                    BotRow(animal, "", "trek", on = true, look = BotLook(animal, true)), size)
                            }
                        }
                        line(listOf("yeti" to 66, "kitten" to 70, "dragon" to 70, "bunny" to 66), 2, 52)
                        line(listOf("frog" to 84, "bear" to 96, "fox" to 92, "axolotl" to 82), 16, 0)
                    }
                    Text("No bots yet", Modifier.padding(top = 30.dp), style = TrekType.inter(28f, FontWeight.Bold), color = c.text)
                    Text("Give one a job. It works on ${host.name}, on a schedule or when you ask, and comes here when it needs you.",
                        Modifier.padding(horizontal = 18.dp).padding(top = 10.dp, bottom = 28.dp), textAlign = TextAlign.Center, style = TrekType.body, color = c.muted)
                    EmberButton("New bot", { nav.push(place(Places.BOT_NEW, id)) }, Modifier.width(210.dp), icon = R.drawable.ic_plus)
                    TextButton({ nav.push(place(Places.ADD_BOT, id)) }, Modifier.padding(top = 10.dp)) {
                        Text("Add one you already have", style = TrekType.inter(15f, FontWeight.Medium), color = c.text)
                    }
                }
            }
            itemsIndexed(bots, key = { _, b -> "bot-" + b.id }) { index, b ->
                var menu by remember { mutableStateOf(false) }
                val lead = index == 0
                val time = b.last?.at?.let { botTime(it, now) }
                val pause = if (b.on) "Pause" else "Resume"
                val actions = buildList {
                    if (b.can_pause == true) add(SwipeAction(pause, c.working) { toggle(b) })
                    add(SwipeAction("Remove", c.danger) { removing = b })
                }
                Box {
                    Swipeable(actions, fullSwipe = false) {
                        val modifier = Modifier.fillMaxWidth().background(c.window).testTag("bot-${b.id}")
                            .combinedClickable(onClick = { open(b) }, onLongClick = { menu = true })
                            .then(if (lead) Modifier.padding(top = 2.dp, bottom = 14.dp)
                                else Modifier.padding(vertical = if (big) 10.dp else 8.dp))
                        val name = if (b.on) c.text else c.muted
                        @Composable fun portrait(size: Int) {
                            Box(if (lead) Modifier.botGround(size * 1.1f) else Modifier) {
                                Box(Modifier.alpha(if (b.on) 1f else .5f)) { Character(model, id, b, size, lead) }
                            }
                        }
                        val title = if (lead) TrekType.inter(22f, FontWeight.Bold) else TrekType.headline
                        if (big) Column(modifier, verticalArrangement = Arrangement.spacedBy(4.dp)) {
                            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                                portrait(if (lead) 96 else 72)
                                Spacer(Modifier.weight(1f).widthIn(min = 8.dp))
                                if (time != null) Text(time, style = TrekType.footnote, color = c.muted)
                            }
                            Text(b.name, color = name, style = title, maxLines = 2, overflow = TextOverflow.Ellipsis)
                            BotLine(b, now)
                        } else if (lead) Column(modifier, horizontalAlignment = Alignment.CenterHorizontally,
                            verticalArrangement = Arrangement.spacedBy(2.dp)) {
                            portrait(124)
                            Box(Modifier.fillMaxWidth().padding(top = 4.dp)) {
                                Text(b.name, Modifier.align(Alignment.Center).padding(horizontal = 64.dp), color = name,
                                    style = title, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                if (time != null) Text(time, Modifier.align(Alignment.CenterEnd), style = TrekType.footnote, color = c.muted)
                            }
                            Box(Modifier.padding(horizontal = 28.dp)) { BotLine(b, now, center = true) }
                        } else Row(modifier, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                            portrait(56)
                            Column(Modifier.weight(1f).padding(top = 5.dp), verticalArrangement = Arrangement.spacedBy(1.dp)) {
                                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                    Text(b.name, Modifier.weight(1f).alignByBaseline(), color = name, style = title, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                    if (time != null) Text(time, Modifier.alignByBaseline(), style = TrekType.footnote, color = c.muted)
                                }
                                BotLine(b, now)
                            }
                        }
                    }
                    TrekMenu(menu, { menu = false }) {
                        MenuRow("Open chat", TrekSymbol.threads) { menu = false; open(b) }
                        MenuRow("Its page", TrekSymbol.agents) { menu = false; page = b.id }
                        if (b.can_pause == true) MenuRow(pause, if (b.on) TrekSymbol.pause else TrekSymbol.play) { menu = false; toggle(b) }
                        MenuDivider()
                        MenuRow("Remove", R.drawable.ic_trash, danger = true) { menu = false; removing = b }
                    }
                }
            }
            list.muse?.let { muse -> item { QuietButton(muse.name, { nav.push(place(Places.MUSE, id)) }) } }
        }
    }
    removing?.let { b -> Confirm("Remove ${b.name}?", "Its threads stay, as any thread.", "Remove", { removing = null }) {
        removing = null
        state.startOrSay(model, "remove-${b.id}") { state.act(BotAction.Remove(b.id)) }
    } }
    bots.firstOrNull { it.id == page }?.let { BotSheet(model, nav, host, it, { page = null }) }
}
