package dev.trek.mobile.demo

import dev.trek.mobile.proto.SecretAsk
import dev.trek.mobile.proto.ServerAsk
import dev.trek.mobile.proto.ServerChoice
import dev.trek.mobile.proto.ServerField
import dev.trek.mobile.proto.ServerForm
import dev.trek.mobile.proto.Steer
import kotlinx.serialization.json.JsonPrimitive

/**
 * The demo computer's other states, as the iPhone's launch arguments put them up (`-TrekDemoServerAsk`,
 * `-TrekDemoSubAsk`, `-TrekDemoNoAnswer`, `-TrekDemoStream`). Set before the demo starts: the
 * pictures set them from a test, as they set [DemoCards.held].
 */
internal object DemoSwitches {
    @Volatile var steers: List<Steer> = emptyList()
    @Volatile var cut: String? = null
    @Volatile var bots: String? = null
    /** Another state of its pull requests ([DemoPulls]). */
    @Volatile var pulls: String? = null
    /** What `t-huts`'s server asks: null one pick; `always` with the choices kept at the server; `form` a form; `off` a computer that takes no "always" from a phone. */
    @Volatile var serverAsk: String? = null
    /** What `t-profile`'s sub-agent asks: null an approval; `risky`, `question`, `plan` or `secret`. */
    @Volatile var subAsk: String? = null
    /** A thread whose transcript the demo computer doesn't send the first time it's asked: it says it couldn't be loaded, and Try again gets it. */
    @Volatile var noAnswer: String? = null
    /** A thread an answer is being written into, a few words at a time. */
    @Volatile var stream: String? = null
    /** The pictures: what would move on by itself holds still (the answer stays part-way). */
    @Volatile var still: Boolean = false

    /** The bar over `t-wrap`'s composer: `offline`, its turn failed with the network, or `muse`, Muse may message it for a while. */
    @Volatile var bar: String? = null

    /** The release the demo computer's updater found, newer than this app: its update shows. */
    @Volatile var release: String? = null
    /** The update doesn't go through, as when the phone is out of the computer's reach. */
    @Volatile var updateFails: Boolean = false
    /** The demo computer doesn't answer what a page asks it for (its bots, rules, settings, Basecamp). */
    @Volatile var asksFail: Boolean = false
    /** It refuses what a thread is told to do, and every changed setting. */
    @Volatile var refuses: Boolean = false
    /** It says there's no side chat yet, and then refuses to start one. */
    @Volatile var startsNoSideChat: Boolean = false
    /** What its word on a thread's side chat waits for. */
    @Volatile var sideChatAfter: kotlinx.coroutines.CompletableDeferred<Unit>? = null
    /** It takes its time over Basecamp: the page stays on "Reading the trail…". */
    @Volatile var asksWait: Boolean = false

    /** `t-worktree`'s last turn failed because its agent's sign-in had ended (the iPhone's `-TrekDemoSignedOut 1`). */
    @Volatile var signedOut: Boolean = false

    fun reset() {
        signedOut = false
        steers = emptyList()
        bots = null
        cut = null
        bar = null
        release = null
        updateFails = false
        asksFail = false
        refuses = false
        sideChatAfter = null
        startsNoSideChat = false
        asksWait = false
        serverAsk = null
        subAsk = null
        noAnswer = null
        stream = null
        still = false
    }
}

/** The thread where a connection asks before it sends something, with invented people and places. */
internal object DemoServerAsk {
    const val THREAD = "t-huts"
    const val REQUEST = "trek-server-ask-1"

    fun ask(kind: String? = DemoSwitches.serverAsk): ServerAsk {
        val form = when (kind) {
            "form" -> ServerForm(
                from = "Hut bookings", tool = "book_bunks", label = "book bunks", message = "Two nights at Glacier Hut, 18 to 20 July.",
                fields = listOf(
                    ServerField("contact", "Contact", required = true, kind = "text", format = "email"),
                    ServerField("bunks", "Bunks", kind = "number", whole = true, default = JsonPrimitive(2)),
                    ServerField("room", "Room", required = true, kind = "choice",
                        choices = listOf(ServerChoice("attic", "The attic"), ServerChoice("hall", "The hall"))),
                    ServerField("quiet", "Quiet hours", kind = "yes_no", default = JsonPrimitive(true)),
                ),
            )
            else -> {
                val kept = if (kind == null) emptyList() else listOf(
                    ServerChoice("ALLOW_AUDIENCE_ALWAYS", "Always allow for these recipients", lasting = true),
                    ServerChoice("ALLOW_TOOL_ALWAYS", "Always allow this tool", lasting = true),
                )
                ServerForm(
                    from = "Gmail", account = "maya@example.com", tool = "send_message", label = "send message",
                    message = "To: huts@example.com\nSubject: Two bunks, 18 to 20 July\n\nHello, could we have two bunks at Glacier Hut for the nights of 18 and 19 July? We arrive around 4 pm.\n\nMaya",
                    fields = listOf(ServerField(
                        "approval_choice", "Allow Trek to send this message?", required = true, kind = "choice",
                        choices = listOf(ServerChoice("ALLOW_ONCE", "Allow once")) + kept + ServerChoice("DENY_ONCE", "Don’t allow", no = true),
                    )),
                )
            }
        }
        return ServerAsk(REQUEST, form, lasting = kind != "off")
    }

    fun waiting(ask: ServerAsk = ask()) = "${ask.form.title}. Answer it on this Mac."
    fun closed(ask: ServerAsk) = "${ask.form.from} asked before “${ask.form.label}” on this Mac."
    fun said(ask: ServerAsk, what: String) = "${ask.form.from} asked before “${ask.form.label}”: $what"
}

/** The demo's secrets, under invented names: the computer puts up its card, and so does this app. */
internal object DemoSecret {
    const val THREAD = "t-weather"
    const val NAME = "SUMMIT_WEATHER_KEY"
    const val WHY = "To fetch tomorrow’s forecast for each hut on the trail map."
    /** What `t-profile`'s sub-agent asks for with [DemoSwitches.subAsk] `secret`. */
    const val SUB_NAME = "BENCH_UPLOAD_TOKEN"
    const val SUB_WHY = "To add the results to the benchmark dashboard."

    val ask = SecretAsk("secret-demo-1", NAME, WHY)
    val subAsk = SecretAsk("secret-demo-2", SUB_NAME, SUB_WHY)

    /** The computer's own words for it. */
    fun waiting(name: String) = "Needs $name. Enter it on this Mac."
    fun closed(name: String) = "Asked for $name on this Mac."
    fun saved(name: String) = "$name saved for this session. The agent has its file's path, not the value."
}

/** An answer of every kind of block, as uneven as a real one, written in step by step. */
internal object DemoStream {
    fun answer(n: Int): String = buildString {
        append("## Step $n\n\n")
        for (k in 0 until 6) {
            append("The transcript keeps the reader's place while **this** grows: part ${k + 1} of step $n says what changed in `store.rs`, and why the list measures each row only once, however long the answer gets.\n\n")
            when (k % 3) {
                0 -> append("- Rows are measured by id\n- A row above the screen moves the offset\n- At the latest, the bottom stays at the latest\n\n")
                1 -> append("```swift\nlet row$k = layout.frame(for: index + $k) // a line long enough to run off the side of a phone's screen\nlet next = row$k.maxY + spacing\n```\n\n")
                else -> append("| Case | Before | After |\n|---|---:|---:|\n| Open | 1.9 s | 80 ms |\n| Type | 120 ms | 4 ms |\n\n")
            }
        }
    }

    /** Where a still picture holds the first answer: part-way into its first code block. */
    fun held(text: String): Int = text.indexOf("let next").let { if (it < 0) text.length / 3 else it + 3 }

    /** The answer in pieces of a few characters, as tokens come. */
    fun tokens(text: String): MutableList<String> = Regex("\\S+\\s*|\\s+").findAll(text).map { it.value }.toMutableList()
}
