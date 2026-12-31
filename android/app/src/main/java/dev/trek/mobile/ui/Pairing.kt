package dev.trek.mobile.ui

import android.widget.Toast
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.clickable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.PairingUi
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType

/** The first screen with nothing paired: what Trek is, how to pair, and the two ways to. */
@Composable
fun WelcomeScreen(onScan: () -> Unit, onType: () -> Unit, onDemo: () -> Unit) {
    val c = Trek.colors
    Box(Modifier.fillMaxSize().background(c.window)) {
        // The trail picture across the top, fading into the ground.
        Backdrop(560.dp)
        Column(
            Modifier.fillMaxSize().verticalScroll(rememberScrollState()).systemBarsPadding().padding(bottom = 40.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(28.dp),
        ) {
            Column(
                Modifier.padding(top = 70.dp, start = 24.dp, end = 24.dp),
                horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(14.dp),
            ) {
                Box(contentAlignment = Alignment.Center) {
                    Box(
                        Modifier.size(140.dp).background(
                            Brush.radialGradient(listOf(Color(0xFFFF7A3D).copy(alpha = 0.5f), Color(0xFFFF7A3D).copy(alpha = 0f))),
                        ),
                    )
                    Image(painterResource(trekMark()), null, Modifier.size(72.dp))
                }
                Text("Trek", style = TrekType.inter(40f, FontWeight.Bold).copy(letterSpacing = (-0.8).sp), color = c.text, modifier = Modifier.semantics { heading() })
                Text(
                    "Every agent. One trail.\nKeep your agents moving from anywhere.",
                    style = TrekType.body, color = c.muted, textAlign = TextAlign.Center,
                )
            }
            Column(
                Modifier.padding(horizontal = 24.dp).fillMaxWidth().glass(RoundedCornerShape(24.dp)).padding(18.dp),
                verticalArrangement = Arrangement.spacedBy(14.dp),
            ) {
                Step(1, "Open Trek on your computer", "Settings › Phone & Machines › Show pairing code")
                Step(2, "Scan the code here, in Trek", "Not with the camera app. Same Wi-Fi, or anywhere over Tailscale")
                Step(3, "Approve, steer and start work", "Agents keep running on your computer")
            }
            Column(Modifier.padding(horizontal = 24.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                InkButton("Scan pairing code", onScan, Modifier.fillMaxWidth().testTag("scan"), icon = R.drawable.ic_qrcode_viewfinder)
                QuietButton("Enter address and code", onType, Modifier.fillMaxWidth().testTag("type-code"))
                Text(
                    "Explore the demo", style = TrekType.inter(15f, FontWeight.Medium), color = c.muted,
                    modifier = Modifier.align(Alignment.CenterHorizontally).clip(RoundedCornerShape(10.dp))
                        .clickable(role = Role.Button, onClick = onDemo).padding(horizontal = 12.dp, vertical = 8.dp).testTag("demo"),
                )
            }
        }
    }
}

/** One numbered step on the welcome card. */
@Composable
private fun Step(n: Int, title: String, detail: String) {
    val c = Trek.colors
    Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.Top) {
        Box(Modifier.size(24.dp).clip(CircleShape).background(c.accent.copy(alpha = 0.14f)), contentAlignment = Alignment.Center) {
            Text("$n", style = TrekType.inter(13f, FontWeight.Bold).copy(fontFeatureSettings = TrekType.tabular), color = c.accent)
        }
        Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(title, style = TrekType.inter(15f, FontWeight.SemiBold), color = c.text)
            Text(detail, style = TrekType.footnote, color = c.muted)
        }
    }
}

/** Typed pairing: the address, the code and the short fingerprint, as the computer shows them. */
@Composable
fun EnterCodeScreen(model: AppModel, onBack: () -> Unit) {
    val c = Trek.colors
    var address by rememberSaveable { mutableStateOf("") }
    var code by rememberSaveable { mutableStateOf("") }
    var fingerprint by rememberSaveable { mutableStateOf("") }
    var error by remember { mutableStateOf<String?>(null) }
    val scroll = rememberScrollState()
    Box(Modifier.fillMaxSize().background(c.sidebar).imePadding()) {
        Column(
            Modifier.fillMaxSize().verticalScroll(scroll).systemBarsPadding().padding(top = BarHeight + 12.dp, bottom = 24.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            LargeTitle("Pair by address")
            Text(
                "Type what your computer shows beside the QR code.",
                style = TrekType.subheadline, color = c.muted, modifier = Modifier.padding(horizontal = 20.dp),
            )
            val mono = TrekType.mono(17f)
            Column(Modifier.padding(horizontal = 16.dp).fillMaxWidth().clip(RoundedCornerShape(24.dp)).background(c.raised)) {
                val pad = PaddingValues(horizontal = 16.dp, vertical = 15.dp)
                TrekField(
                    address, { address = it; error = null }, "Address, e.g. 192.168.1.20:7420", Modifier.testTag("address"),
                    style = TrekType.body, leading = TrekSymbol.computer, ground = Color.Transparent, padding = pad,
                    keyboard = KeyboardOptions(keyboardType = KeyboardType.Uri),
                )
                HorizontalDivider(Modifier.padding(start = 39.dp), thickness = 0.5.dp, color = c.border)
                TrekField(
                    code, { code = it; error = null }, "Pairing code, e.g. K7Q2-9XMV", Modifier.testTag("code"),
                    style = if (code.isEmpty()) TrekType.body else mono, leading = R.drawable.ic_qrcode_viewfinder, ground = Color.Transparent, padding = pad,
                    keyboard = KeyboardOptions(capitalization = KeyboardCapitalization.Characters, keyboardType = KeyboardType.Ascii),
                )
                HorizontalDivider(Modifier.padding(start = 39.dp), thickness = 0.5.dp, color = c.border)
                TrekField(
                    fingerprint, { fingerprint = it; error = null }, "Fingerprint", Modifier.testTag("fingerprint"),
                    style = if (fingerprint.isEmpty()) TrekType.body else mono, leading = TrekSymbol.supervised, ground = Color.Transparent, padding = pad,
                    keyboard = KeyboardOptions(capitalization = KeyboardCapitalization.Characters, keyboardType = KeyboardType.Ascii),
                )
            }
            Text(
                "Leave the fingerprint empty only for a computer that doesn't encrypt its connection.",
                style = TrekType.footnote, color = c.muted, modifier = Modifier.padding(horizontal = 20.dp),
            )
            error?.let {
                Row(Modifier.padding(horizontal = 20.dp), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    Icon(painterResource(TrekSymbol.alert), null, tint = c.failed, modifier = Modifier.padding(top = 1.dp).size(sym(13f)))
                    Text(it, color = c.failed, style = TrekType.footnote, modifier = Modifier.testTag("pair-error"))
                }
            }
            InkButton("Continue", {
                error = model.offerTyped(address, code, fingerprint)
            }, Modifier.padding(horizontal = 16.dp).fillMaxWidth().testTag("continue"))
        }
        TopGround(under = scroll.value > 0, title = "Pair by address", showTitle = scroll.value > 120, leading = {
            GlassCircle(R.drawable.ic_chevron_left, "Back", onBack, Modifier.testTag("back"))
        })
    }
}

/**
 * Over every screen while pairing: "Pair with <name>?" (nothing is sent until the user says so),
 * the "Unencrypted connection" warning for a computer without TLS, progress, and the outcome.
 */
@Composable
fun PairingDialogs(model: AppModel, pairing: PairingUi?, onPaired: () -> Unit) {
    val context = LocalContext.current
    when (pairing) {
        null -> Unit
        is PairingUi.Confirm -> if (pairing.encrypted) {
            AlertDialog(
                onDismissRequest = model::cancelPairing,
                icon = { Icon(painterResource(TrekSymbol.supervised), null, Modifier.size(sym(20f))) },
                title = { Text("Pair with ${pairing.link.name ?: "this computer"}?") },
                text = {
                    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        Text(pairing.link.address, style = Trek.mono, color = Trek.colors.text)
                        Text("Check that your computer shows this fingerprint:", color = Trek.colors.muted)
                        Text(
                            pairing.shortFingerprint ?: "",
                            style = Trek.mono.copy(fontWeight = FontWeight.Medium),
                            color = Trek.colors.text,
                            modifier = Modifier.testTag("confirm-fingerprint"),
                        )
                    }
                },
                confirmButton = {
                    val guard = rememberTouchGuard()
                    TextButton(
                        onClick = { if (guard.obscured) Toast.makeText(context, OBSCURED, Toast.LENGTH_LONG).show() else model.pair(pairing) },
                        modifier = Modifier.watchObscured(guard).testTag("confirm-pair"),
                    ) { Text("Pair") }
                },
                dismissButton = { TextButton(onClick = model::cancelPairing) { Text("Cancel") } },
            )
        } else {
            AlertDialog(
                onDismissRequest = model::cancelPairing,
                icon = { Icon(painterResource(TrekSymbol.fullAccess), null, Modifier.size(sym(20f)), tint = Trek.colors.failed) },
                title = { Text("Unencrypted connection") },
                text = {
                    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        Text(pairing.link.address, style = Trek.mono, color = Trek.colors.text, modifier = Modifier.testTag("plain-address"))
                        Text(
                            "${pairing.link.name ?: "This computer"} doesn't encrypt its connection. Anyone on this network could read your threads " +
                                "and the token this phone gets. Pair only on a network you trust, or update Trek on the computer.",
                        )
                    }
                },
                confirmButton = {
                    val guard = rememberTouchGuard()
                    TextButton(
                        onClick = { if (guard.obscured) Toast.makeText(context, OBSCURED, Toast.LENGTH_LONG).show() else model.pair(pairing) },
                        modifier = Modifier.watchObscured(guard).testTag("pair-plain"),
                    ) {
                        Text("Pair without encryption", color = Trek.colors.failed)
                    }
                },
                dismissButton = { TextButton(onClick = model::cancelPairing) { Text("Cancel") } },
            )
        }
        is PairingUi.Working -> AlertDialog(
            onDismissRequest = {},
            title = { Text("Pairing with ${pairing.name}") },
            text = {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                    CircularProgressIndicator(Modifier.size(22.dp), color = Trek.colors.working, strokeWidth = 2.5.dp)
                    Text(pairing.detail)
                }
            },
            confirmButton = {},
            dismissButton = { TextButton(onClick = model::cancelPairing) { Text("Cancel") } },
        )
        is PairingUi.Failed -> AlertDialog(
            onDismissRequest = model::dismissPairing,
            title = { Text("Couldn't pair") },
            text = { Text(pairing.text) },
            confirmButton = { TextButton(onClick = model::dismissPairing) { Text("OK") } },
        )
        is PairingUi.Done -> AlertDialog(
            onDismissRequest = { model.dismissPairing(); onPaired() },
            title = { Text("Paired with ${pairing.name}") },
            text = { Text("Its threads show here, and what needs you comes first.") },
            confirmButton = {
                TextButton(onClick = { model.dismissPairing(); onPaired() }, modifier = Modifier.testTag("paired-ok")) { Text("Done") }
            },
        )
        is PairingUi.Replace -> AlertDialog(
            onDismissRequest = model::dismissPairing,
            title = { Text("Replace ${pairing.pairing.name}?") },
            text = {
                Text(
                    "This phone was paired with ${pairing.pairing.name} before, with fingerprint ${pairing.before}. It now answers with " +
                        "${pairing.now}. If you reinstalled Trek there or reset its phone settings, replace it. If not, cancel: " +
                        "something else may be answering in its place.",
                )
            },
            confirmButton = {
                val guard = rememberTouchGuard()
                TextButton(
                    onClick = { if (guard.obscured) Toast.makeText(context, OBSCURED, Toast.LENGTH_LONG).show() else model.replace(pairing) },
                    modifier = Modifier.watchObscured(guard).testTag("replace"),
                ) { Text("Replace") }
            },
            dismissButton = { TextButton(onClick = model::dismissPairing) { Text("Cancel") } },
        )
    }
}

/** Said when a tap on Pair or Allow came through another app's window. */
const val OBSCURED = "Another app is drawn over Trek, so that tap didn't count. Close it and try again."
