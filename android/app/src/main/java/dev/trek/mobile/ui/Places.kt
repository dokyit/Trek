package dev.trek.mobile.ui

import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import dev.trek.mobile.ui.phone.ChatGPTPage
import dev.trek.mobile.ui.phone.ServerPage
import dev.trek.mobile.ui.phone.ProviderPage
import dev.trek.mobile.ui.phone.ProvidersPage
import dev.trek.mobile.ui.phone.PhoneModelsPage
import dev.trek.mobile.ui.phone.SubscriptionsPage
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.ui.integrations.AccountPage
import dev.trek.mobile.ui.integrations.AddBotPage
import dev.trek.mobile.ui.integrations.BotPage
import dev.trek.mobile.ui.integrations.BotsPage
import dev.trek.mobile.ui.integrations.CatalogEntryPage
import dev.trek.mobile.ui.integrations.CatalogGroupPage
import dev.trek.mobile.ui.integrations.CatalogPage
import dev.trek.mobile.ui.integrations.ConnectBotPage
import dev.trek.mobile.ui.integrations.ConnectionPage
import dev.trek.mobile.ui.integrations.ConnectionsPage
import dev.trek.mobile.ui.integrations.GroupSetUpPage
import dev.trek.mobile.ui.integrations.HireBotPage
import dev.trek.mobile.ui.integrations.IntegrationKind
import dev.trek.mobile.ui.integrations.IntegrationPlace
import dev.trek.mobile.ui.integrations.MusePage
import dev.trek.mobile.ui.settings.AppearancePage
import dev.trek.mobile.ui.settings.ComputerSettingsPage
import dev.trek.mobile.ui.settings.FeedbackPage
import dev.trek.mobile.ui.settings.HandHoldingPage
import dev.trek.mobile.ui.settings.MachinePage
import dev.trek.mobile.ui.settings.RulesPage
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType

/**
 * The screens pushed by name over the tabs, and where on the iPhone each lives: Bots and Study
 * are pages of Basecamp, Connections a page of Settings. A new screen gets a name here and a
 * line in [PlaceBody]; its own file draws it.
 */
object Places {
    /** The computer's bots (`IntegrationPlace(kind: .bots)`). */
    const val BOTS = "bots"
    const val BOT_CHAT = "bot-chat"
    /** New bot: a computer's kinds, or (its key after the computer) one kind's form. */
    const val BOT_NEW = "bot-new"
    /** One bot's page, about a computer and the bot. */
    const val BOT = "bot"
    /** Muse's page, about a computer. */
    const val MUSE = "muse"
    /** Adding a bot to a computer: which kind, then one of Trek's own or one from a platform. */
    const val ADD_BOT = "add-bot"
    const val HIRE_BOT = "hire-bot"
    const val CONNECT_BOT = "connect-bot"
    /** Study mode (`StudyPlace`). */
    const val STUDY = "study"
    /** The pull requests of the computer's projects (`PullRequestsPlace`). */
    const val PULL_REQUESTS = "pull-requests"
    /** The computer's connections (`IntegrationPlace` from Settings). */
    const val CONNECTIONS = "connections"
    /** One server's page, about a computer and the server. */
    const val CONNECTION = "connection"
    /** One account's page, about a computer and the account. */
    const val ACCOUNT = "connection-account"
    /** What can be connected, and one of them: a server, or an app of a group signed in to together. */
    const val CATALOG = "catalog"
    const val CATALOG_ENTRY = "catalog-entry"
    const val CATALOG_GROUP = "catalog-group"
    /** Another account where the computer has nothing to sign in as yet. */
    const val GROUP_SET_UP = "group-set-up"
    /** Settings › Appearance. */
    const val APPEARANCE = "appearance"
    /** One machine: its agents, how it's reached, Unpair. */
    const val MACHINE = "machine"
    /** Plan usage: about a computer, or the picked one's (from Basecamp). */
    const val USAGE = "usage"
    /** An open note, about a computer and the note: a page of Notes, so the tab bar stays under it. */
    const val NOTE = "note"
    /** A computer's own settings this phone may change, its hand-holding levels and its permission rules. */
    const val COMPUTER = "computer-settings"
    const val HAND_HOLDING = "hand-holding"
    const val RULES = "rules"
    /** Send feedback. */
    const val FEEDBACK = "feedback"
    /** This phone's own models: what's set up, the subscriptions, the services with a key, one of them, a server (none: adding one), the ChatGPT plan. */
    const val PHONE_MODELS = "phone-models"
    const val SUBSCRIPTIONS = "subscriptions"
    const val PROVIDERS = "providers"
    const val PROVIDER = "provider"
    const val SERVER = "server"
    const val CHATGPT = "chatgpt"
}

/** Draws a [Screen.Place]. A name nobody draws yet shows its bare screen, so nothing crashes. */
@Composable
fun PlaceBody(model: AppModel, place: Screen.Place, nav: Nav) {
    val host = place.arg(0)
    when (place.route) {
        // Not about a computer yet: the one that has bots, or a list to pick from.
        Places.BOTS -> if (host == null) IntegrationPlace(model, nav, IntegrationKind.Bots) else BotsPage(model, nav, host)
        Places.BOT_CHAT -> dev.trek.mobile.ui.integrations.BotConversationPage(model, nav, host.orEmpty(), place.arg(1).orEmpty(), place.arg(2))
        Places.BOT_NEW -> dev.trek.mobile.ui.integrations.NewBot(model, nav, host.orEmpty(), place.arg(1))
        Places.BOT -> BotPage(model, nav, host.orEmpty(), place.arg(1).orEmpty())
        Places.MUSE -> MusePage(model, nav, host.orEmpty())
        Places.ADD_BOT -> AddBotPage(model, nav, host.orEmpty())
        Places.HIRE_BOT -> HireBotPage(model, nav, host.orEmpty())
        Places.CONNECT_BOT -> ConnectBotPage(model, nav, host.orEmpty(), place.arg(1).orEmpty())
        Places.STUDY -> StudyScreen(model, nav)
        Places.PULL_REQUESTS -> PullRequestsPlace(model, nav)
        Places.CONNECTIONS -> if (host == null) IntegrationPlace(model, nav, IntegrationKind.Connections) else ConnectionsPage(model, nav, host)
        Places.CONNECTION -> ConnectionPage(model, nav, host.orEmpty(), place.arg(1).orEmpty())
        Places.ACCOUNT -> AccountPage(model, nav, host.orEmpty(), place.arg(1).orEmpty())
        Places.CATALOG -> CatalogPage(model, nav, host.orEmpty())
        Places.CATALOG_ENTRY -> CatalogEntryPage(model, nav, host.orEmpty(), place.arg(1).orEmpty())
        Places.CATALOG_GROUP -> CatalogGroupPage(model, nav, host.orEmpty(), place.arg(1).orEmpty())
        Places.GROUP_SET_UP -> GroupSetUpPage(model, nav, host.orEmpty(), place.arg(1).orEmpty())
        Places.USAGE -> UsagePage(model, nav, host)
        Places.APPEARANCE -> AppearancePage(model, nav)
        Places.MACHINE -> MachinePage(model, nav, host.orEmpty())
        Places.COMPUTER -> ComputerSettingsPage(model, nav, host.orEmpty())
        Places.HAND_HOLDING -> HandHoldingPage(model, nav, host.orEmpty())
        Places.RULES -> RulesPage(model, nav, host.orEmpty())
        Places.FEEDBACK -> FeedbackPage(model, nav)
        Places.PHONE_MODELS -> PhoneModelsPage(model, nav)
        Places.SUBSCRIPTIONS -> SubscriptionsPage(model, nav)
        Places.PROVIDERS -> ProvidersPage(model, nav)
        Places.PROVIDER -> ProviderPage(model, nav, place.arg(0).orEmpty())
        Places.SERVER -> ServerPage(model, nav, place.arg(0))
        Places.CHATGPT -> ChatGPTPage(model, nav)
        Places.NOTE -> NoteScreen(model, host.orEmpty(), place.arg(1).orEmpty(), onBack = nav::pop, isOpen = { nav.isOpen(place) })
        else -> PushedScreen(place.route, onBack = nav::pop) {}
    }
}

/** What a place is, in a line, and its symbol (the iPhone's `IntegrationKind` and `StudySessions`). */
enum class PlaceKind(val route: String, val title: String, val icon: Int, val summary: String) {
    Bots(Places.BOTS, "Bots", TrekSymbol.bots, "Telegram, MausBot, Manus and Trek's own"),
    Study(Places.STUDY, "Study", TrekSymbol.study, "Learn, practise, take a quiz or solve a problem, with a tutor"),
    Pulls(Places.PULL_REQUESTS, "Pull requests", TrekSymbol.pullRequest, "Those of your projects, and what needs you"),
    Connections(Places.CONNECTIONS, "Connections", TrekSymbol.connections, "Google Workspace, Microsoft 365, GitHub and more"),
}

/**
 * The places Basecamp opens on a phone, where the tab bar has no room for more: Bots, Study and,
 * from a computer that has them, its pull requests (Connections are in Settings). In words: no box
 * round any, and the symbols quiet (the accent is for what's chosen, docs/COLOUR.md). The iPhone's
 * `BasecampPlaceRows`.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun BasecampPlaceRows(pulls: Boolean, onOpen: (String) -> Unit, modifier: Modifier = Modifier) {
    val c = Trek.colors
    FlowRow(modifier.fillMaxWidth().padding(horizontal = 4.dp), horizontalArrangement = Arrangement.spacedBy(22.dp)) {
        for (p in listOfNotNull(PlaceKind.Bots, PlaceKind.Study, PlaceKind.Pulls.takeIf { pulls })) {
            val source = remember { MutableInteractionSource() }
            Row(
                Modifier.heightIn(min = 44.dp).pressable(source, small = true)
                    .clickable(source, indication = null, role = Role.Button) { onOpen(p.route) }
                    .testTag("place-${p.route}"),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(7.dp),
            ) {
                Symbol(p.icon, 15f, c.muted)
                Text(p.title, style = TrekType.inter(15f, FontWeight.SemiBold), color = c.text)
                Symbol(R.drawable.ic_chevron_right, 11f, c.muted)
            }
        }
    }
}
