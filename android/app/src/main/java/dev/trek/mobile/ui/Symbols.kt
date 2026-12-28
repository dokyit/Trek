package dev.trek.mobile.ui

import androidx.compose.foundation.layout.size
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import dev.trek.mobile.R

/**
 * The square an `ic_` drawing takes to look as large as the iPhone's symbol at [points] of text.
 * Most need 1.2 times the points; a wide symbol fills its square from side to side, so it needs more.
 */
fun symbolSize(icon: Int, points: Float): Dp = (points * (WIDE[icon] ?: 1.2f)).dp

/** One of the iPhone's symbols, sized as the iPhone sizes it: by the points of its font. */
@Composable
fun Symbol(icon: Int, points: Float, tint: Color, modifier: Modifier = Modifier, label: String? = null) =
    Icon(painterResource(icon), label, modifier.size(symbolSize(icon, points)), tint)

private val WIDE = mapOf(
    R.drawable.ic_battery_100percent to 1.49f,
    R.drawable.ic_cellularbars to 1.29f,
    R.drawable.ic_chevron_left_forwardslash_chevron_right to 1.41f,
    R.drawable.ic_circle_grid_2x1 to 1.33f,
    R.drawable.ic_cloud to 1.22f,
    R.drawable.ic_doc_on_doc to 1.26f,
    R.drawable.ic_eye to 1.34f,
    R.drawable.ic_eye_slash to 1.34f,
    R.drawable.ic_hammer to 1.27f,
    R.drawable.ic_key_slash to 1.22f,
    R.drawable.ic_paintpalette to 1.22f,
    R.drawable.ic_photo_badge_exclamationmark to 1.42f,
    R.drawable.ic_photo_badge_plus to 1.42f,
    R.drawable.ic_photo_on_rectangle to 1.24f,
    R.drawable.ic_scissors to 1.3f,
    R.drawable.ic_square_and_arrow_up to 1.21f,
    R.drawable.ic_text_line_last_and_arrowtriangle_forward to 1.45f,
)

/**
 * Trek's own symbols, as the iPhone's `TrekSymbol` has them (Theme.swift): the icons the desktop app
 * draws, one for each idea, so a place, a status, a tool or a Git step looks the same everywhere.
 * `android/tools/trek-symbols.py` makes the drawings named here. Their margin is in the drawing, so
 * they take the same box as every other symbol ([sym], [symbolSize]). What the phone's system draws
 * itself (share, close, back, delete, copy, photos, text formatting) stays an `ic_` drawing.
 *
 * `crates/trek-assets/tests/phone_symbols.rs` holds these to the desktop's and to the iPhone's.
 */
object TrekSymbol {
    // Places and pages.
    val threads = R.drawable.lucide_message_square
    val basecamp = R.drawable.lucide_tent
    val notes = R.drawable.lucide_notebook_pen
    val study = R.drawable.lucide_graduation_cap
    /** One of Trek's own soft creatures, drawn for Trek. */
    val bots = R.drawable.trek_bots
    val search = R.drawable.lucide_search
    val settings = R.drawable.lucide_settings
    val newThread = R.drawable.lucide_square_pen
    /** Agents, and the accounts they run on. */
    val agents = R.drawable.lucide_circle_user_round
    val skills = R.drawable.lucide_scroll_text
    /** Models: on this device, by key, or of a server. */
    val models = R.drawable.lucide_box
    /** An interactive page an agent made. */
    val artifact = R.drawable.lucide_shapes
    val connections = R.drawable.lucide_plug
    val permissions = R.drawable.lucide_shield_check
    val key = R.drawable.lucide_key_round
    /** Trek's own settings on a computer. */
    val general = R.drawable.lucide_settings_2
    val appearance = R.drawable.lucide_palette
    val notifications = R.drawable.lucide_bell
    val privacy = R.drawable.lucide_shield
    val about = R.drawable.lucide_info
    val feedback = R.drawable.lucide_megaphone
    /** A plan's limits, and a turn that ran into one. */
    val usage = R.drawable.lucide_gauge

    // Where work runs.
    /** A new thread in the project's own folder, or in a worktree of its own. */
    val local = R.drawable.lucide_folder_git_2
    val worktree = R.drawable.lucide_git_branch_plus
    val computer = R.drawable.lucide_laptop
    val server = R.drawable.lucide_server
    val folder = R.drawable.lucide_folder

    /** The access levels, as the desktop's `hand_icon` has them. Auto finds its own way. */
    val supervised = R.drawable.lucide_lock
    val edits = R.drawable.lucide_file_pen
    val auto = R.drawable.lucide_route
    val fullAccess = R.drawable.lucide_lock_open

    // How a thread is doing, and what it waits for.
    val needsYou = R.drawable.lucide_hand
    val question = R.drawable.lucide_message_circle_question_mark
    val plan = R.drawable.lucide_list_checks
    val failed = R.drawable.lucide_circle_x
    val done = R.drawable.lucide_circle_check
    /** Waiting its turn, or for a limit to reset. */
    val paused = R.drawable.lucide_clock
    val interrupted = R.drawable.lucide_rotate_ccw_clock
    val warning = R.drawable.lucide_triangle_alert
    val alert = R.drawable.lucide_circle_alert
    /** A turn's checks passed. */
    val verified = R.drawable.lucide_badge_check
    val update = R.drawable.lucide_circle_arrow_up

    // What you do to a thread or a message.
    val pin = R.drawable.lucide_pin
    val unpin = R.drawable.lucide_pin_off
    val snooze = R.drawable.lucide_clock
    val archive = R.drawable.lucide_archive
    val inbox = R.drawable.lucide_inbox
    val settle = R.drawable.lucide_check
    val unread = R.drawable.lucide_circle_dashed
    val rename = R.drawable.lucide_pencil
    val fork = R.drawable.lucide_git_fork
    val undo = R.drawable.lucide_undo_2
    val retry = R.drawable.lucide_refresh_cw
    val rewind = R.drawable.lucide_rotate_ccw_clock
    val stop = R.drawable.lucide_square
    val play = R.drawable.lucide_play
    val pause = R.drawable.lucide_pause
    val send = R.drawable.lucide_send
    /** It goes on with another agent, or on another computer. */
    val handoff = R.drawable.lucide_arrow_left_right
    /** It came from another thread. */
    val from = R.drawable.lucide_corner_down_right

    // The composer's.
    /** Consult: other models asked before the agent acts. */
    val consult = R.drawable.lucide_messages_square
    /** A side chat: one bubble, where Consult is two. */
    val sideChat = R.drawable.lucide_message_square
    /** The agent says back what was asked before it starts. */
    val restate = R.drawable.lucide_message_square_quote
    /** Fast mode, for the models that have it. */
    val fast = R.drawable.lucide_zap
    /** A slash command, and a command an agent runs. */
    val command = R.drawable.lucide_square_terminal
    val compact = R.drawable.lucide_chevrons_down_up
    val expand = R.drawable.lucide_chevrons_up_down
    val attachment = R.drawable.lucide_paperclip
    val quote = R.drawable.lucide_quote

    // What an agent does (the desktop's `kind_icon`s).
    val read = R.drawable.lucide_file_text
    val edit = R.drawable.lucide_pencil
    val web = R.drawable.lucide_globe
    val subAgents = R.drawable.lucide_users
    val tool = R.drawable.lucide_wrench
    val thought = R.drawable.lucide_brain
    val shell = R.drawable.lucide_terminal
    val monitor = R.drawable.lucide_radar
    val background = R.drawable.lucide_activity

    // Git.
    val branch = R.drawable.lucide_git_branch
    val merge = R.drawable.lucide_git_merge
    val pullRequest = R.drawable.lucide_git_pull_request
    val diff = R.drawable.lucide_file_diff
    val push = R.drawable.lucide_arrow_up
    val pull = R.drawable.lucide_arrow_down

    // What a study session does.
    val practice = R.drawable.lucide_repeat
    val quiz = R.drawable.lucide_list_checks
    val solve = R.drawable.lucide_square_function
    val research = R.drawable.lucide_search
    val studyRead = R.drawable.lucide_file_text
    val book = R.drawable.lucide_book_open
    val lesson = R.drawable.lucide_video

    // Charts and diagrams, by what they draw.
    val bars = R.drawable.lucide_chart_bar_big
    val lines = R.drawable.lucide_chart_spline
    val donut = R.drawable.lucide_chart_pie
    val stats = R.drawable.lucide_gauge
    val table = R.drawable.lucide_table_2
    val heatmap = R.drawable.lucide_grid_3x3
    val treemap = R.drawable.lucide_layout_dashboard
    val timeline = R.drawable.lucide_chart_gantt
    val flow = R.drawable.lucide_workflow
    val layers = R.drawable.lucide_layers
    val mockup = R.drawable.lucide_app_window
    val text = R.drawable.lucide_text_align_start
    val chart = R.drawable.lucide_chart_no_axes_column

    // The composer's chips are semibold on the iPhone: the same icons in a heavier line.
    val supervisedSemibold = R.drawable.lucide_lock_semibold
    val editsSemibold = R.drawable.lucide_file_pen_semibold
    val autoSemibold = R.drawable.lucide_route_semibold
    val fullAccessSemibold = R.drawable.lucide_lock_open_semibold
    val planSemibold = R.drawable.lucide_list_checks_semibold
    val consultSemibold = R.drawable.lucide_messages_square_semibold
    val compactSemibold = R.drawable.lucide_chevrons_down_up_semibold
}
