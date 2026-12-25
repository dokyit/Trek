package dev.trek.mobile

import android.app.Activity
import android.content.Intent
import android.os.Bundle
import dev.trek.mobile.phone.OpenRouterSignIn
import dev.trek.mobile.ui.integrations.SignInTab

/** Takes a link opened in another app to Trek, over whatever was open in it, and is gone. */
class LinkActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // The way back from a sign-in's page, which any page could send: nothing is open to come back from.
        if (intent.data?.scheme == "trek-signed-in" && !SignInTab.isOpen) return finish()
        // Bringing Trek forward closes the browser. Let only the matching request do that.
        if (intent.data?.scheme == "trek-openrouter") {
            intent.dataString?.let(OpenRouterSignIn::arrived)
            return finish()
        }
        startActivity(
            Intent(this, MainActivity::class.java).setData(intent.data)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP),
        )
        finish()
    }
}
