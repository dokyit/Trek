package dev.trek.mobile.phone

/**
 * The user's Hugging Face accounts on this phone: signed in with the browser ([HuggingFaceSignIn]),
 * or with a token they pasted. One runs models at Hugging Face's Inference Providers, a provider
 * like the others.
 */
object HuggingFace {
    const val ID = "huggingface"
    /** Where the first account's sign-in is kept. */
    const val RECORD = "huggingface.account"
    /**
     * Trek's client is this file on Trek's site (a Client ID Metadata Document): no registration and
     * no secret, as suits an app whose source is public. Kilo takes it too.
     */
    const val CLIENT_ID = "https://trekdesktop.com/.well-known/oauth-cimd"
    /** Who you are; Inference Providers; public models whose owners gave you access. */
    val SCOPES = listOf("openid", "profile", "inference-api", "gated-repos")
    const val SITE = "https://huggingface.co"
    /** Where a token is made, with the one permission it needs ticked. */
    const val TOKENS_PAGE = "https://huggingface.co/settings/tokens/new?ownUserPermissions=inference.serverless.write&tokenType=fineGrained"
    const val USAGE = "https://huggingface.co/settings/inference-providers/overview"
}
