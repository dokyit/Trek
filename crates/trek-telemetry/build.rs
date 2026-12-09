// The PostHog key and host (`config::build_key`) and Sentry's environment are compiled in: a
// build after one changes must see the new value, not reuse the last one.
fn main() {
    println!("cargo:rerun-if-env-changed=TREK_POSTHOG_KEY");
    println!("cargo:rerun-if-env-changed=TREK_POSTHOG_HOST");
    // The channel a release is built for: Sentry's environment (`crashes::environment`).
    println!("cargo:rerun-if-env-changed=TREK_SENTRY_ENVIRONMENT");
}
