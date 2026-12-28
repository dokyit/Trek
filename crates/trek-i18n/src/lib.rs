//! Trek's words in the user's language (docs/LOCALIZATION.md).
//!
//! The catalog is Fluent: `locales/<language>/*.ftl`, embedded in the binary by `build.rs`. Code
//! asks for a message by its key with [`t!`]: `t!("settings-general-agent")`, or with named
//! arguments, `t!("inbox-settle-days", days = 3)`. A key the language lacks comes in English; a
//! key English lacks comes back as itself (the catalog's tests make sure none does).
//!
//! The language is one for the whole app, chosen in Settings › General › Language or taken from
//! the system's preferred languages ([`apply`]). Every render reads it, so a change shows in every
//! window at the next frame.

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentError, FluentResource, FluentValue};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use trek_words::Os;
use unic_langid::LanguageIdentifier;

mod catalog {
    include!(concat!(env!("OUT_DIR"), "/catalog.rs"));
}
mod said;

pub use said::{Said, Value as SaidValue};

/// Every catalog file: (language code, file name, its text).
pub use catalog::FILES;

/// A language Trek can be shown in.
#[derive(Debug, PartialEq, Eq)]
pub struct Language {
    /// Its tag, also the folder name under `locales/`.
    pub code: &'static str,
    /// Its name in itself, as the Language picker lists it: "Deutsch", "日本語".
    pub name: &'static str,
    /// Its name in English, for logs and the docs.
    pub english: &'static str,
    /// Whether it's offered. A language may be ready only once it has every key English has
    /// and every screen in [`SCREENS`] reads from the catalog (the catalog's tests hold it to
    /// both). One that isn't is listed only with `TREK_LANGUAGE_PREVIEW=1`, for checking work
    /// in progress.
    pub ready: bool,
}

/// Every language, English first (the fallback for any key another lacks).
pub static LANGUAGES: &[Language] = &[
    Language {
        code: "en",
        name: "English",
        english: "English",
        ready: true,
    },
    Language {
        code: "de",
        name: "Deutsch",
        english: "German",
        ready: false,
    },
    Language {
        code: "it",
        name: "Italiano",
        english: "Italian",
        ready: false,
    },
    Language {
        code: "ja",
        name: "日本語",
        english: "Japanese",
        ready: false,
    },
];

/// One of Trek's main screens, and whether its words come from the catalog.
#[derive(Debug)]
pub struct Screen {
    pub name: &'static str,
    pub in_catalog: bool,
}

/// Trek's main screens. Until every one reads from the catalog, a language other than English
/// would show mostly English, so none may be ready.
pub static SCREENS: &[Screen] = &[
    Screen {
        name: "Menu bar",
        in_catalog: true,
    },
    Screen {
        name: "Onboarding",
        in_catalog: true,
    },
    Screen {
        name: "Sidebar and inbox",
        in_catalog: true,
    },
    Screen {
        name: "Thread view",
        in_catalog: true,
    },
    Screen {
        name: "Composer",
        in_catalog: true,
    },
    Screen {
        name: "Command palette",
        in_catalog: true,
    },
    Screen {
        name: "Settings",
        in_catalog: false,
    },
    Screen {
        name: "Errors and notices",
        in_catalog: true,
    },
];

/// English: what every other language falls back to.
pub fn english() -> &'static Language {
    &LANGUAGES[0]
}

/// The language a tag names (`de`, `ja`, case and `_` or `-` aside), if Trek has it.
pub fn by_code(code: &str) -> Option<&'static Language> {
    let code = code.trim().replace('_', "-");
    LANGUAGES
        .iter()
        .find(|l| l.code.eq_ignore_ascii_case(&code))
}

/// Whether the catalog has any file for `code`.
pub fn has_catalog(code: &str) -> bool {
    FILES.iter().any(|(lang, _, _)| *lang == code)
}

fn preview() -> bool {
    #[cfg(feature = "test-support")]
    if let Some(on) = test::PREVIEW.with(|p| p.get()) {
        return on;
    }
    std::env::var_os("TREK_LANGUAGE_PREVIEW").is_some_and(|v| v != "0" && !v.is_empty())
}

/// The languages the picker lists, English first: the ready ones, and with
/// `TREK_LANGUAGE_PREVIEW=1` every one that has a catalog.
pub fn listed() -> Vec<&'static Language> {
    let preview = preview();
    LANGUAGES
        .iter()
        .filter(|l| l.ready || (preview && has_catalog(l.code)))
        .collect()
}

/// Whether there's a choice to make: a language besides English is listed.
pub fn offered() -> bool {
    listed().len() > 1
}

/// The first of the system's preferred languages (`de-DE`, `ja_JP.UTF-8`) that
/// Trek lists, English when it lists none of them. A preferred English stops the search: someone
/// who put English before German wants English.
pub fn from_system<S: AsRef<str>>(preferred: impl IntoIterator<Item = S>) -> &'static Language {
    pick_language(&listed(), preferred).unwrap_or_else(english)
}

/// The language of `listed` the first preferred tag names: by its whole tag (`pt-BR` is
/// `pt-BR`, not another Portuguese), else by its base language (`de-AT` is `de`).
fn pick_language<S: AsRef<str>>(
    listed: &[&'static Language],
    preferred: impl IntoIterator<Item = S>,
) -> Option<&'static Language> {
    for tag in preferred {
        let tag = tag
            .as_ref()
            .split(['.', '@'])
            .next()
            .unwrap_or("")
            .replace('_', "-");
        let base = tag.split('-').next().unwrap_or("");
        if base.is_empty() {
            continue;
        }
        if let Some(found) = listed.iter().find(|l| l.code.eq_ignore_ascii_case(&tag)) {
            return Some(found);
        }
        let same_base = |l: &&&Language| {
            l.code
                .split('-')
                .next()
                .is_some_and(|b| b.eq_ignore_ascii_case(base))
        };
        if let Some(found) = listed.iter().find(same_base) {
            return Some(found);
        }
    }
    None
}

/// The system's preferred languages, most preferred first. A test's system prefers English,
/// whatever the computer running it does.
pub fn system_languages() -> Vec<String> {
    if cfg!(feature = "test-support") {
        return vec!["en".to_string()];
    }
    sys_locale::get_locales().collect()
}

/// The language a choice means: one the picker lists by its code, or for `None` (Same as system),
/// or a language no longer listed, the system's.
pub fn resolve<S: AsRef<str>>(
    choice: Option<&str>,
    preferred: impl IntoIterator<Item = S>,
) -> &'static Language {
    let listed = listed();
    choice
        .and_then(by_code)
        .filter(|l| listed.contains(l))
        .unwrap_or_else(|| from_system(preferred))
}

static CURRENT: AtomicUsize = AtomicUsize::new(0);

fn current_index() -> usize {
    #[cfg(feature = "test-support")]
    if let Some(i) = test::CURRENT.with(|c| c.get()) {
        return i;
    }
    CURRENT.load(Ordering::Relaxed)
}

/// The language Trek is shown in now.
pub fn current() -> &'static Language {
    &LANGUAGES[current_index()]
}

/// Show Trek in `language` from the next frame. Whether that changed it.
pub fn set(language: &'static Language) -> bool {
    let i = LANGUAGES.iter().position(|l| l == language).unwrap_or(0);
    #[cfg(feature = "test-support")]
    {
        // Tests run side by side on threads of one process: each keeps a language of its own.
        let before = test::CURRENT.with(|c| c.replace(Some(i)));
        return before.unwrap_or(0) != i;
    }
    #[allow(unreachable_code)]
    {
        let before = CURRENT.swap(i, Ordering::Relaxed);
        if before != i {
            tracing::info!("language: {}", LANGUAGES[i].english);
        }
        before != i
    }
}

/// Follow the user's choice (`None` is Same as system). Whether the language changed.
pub fn apply(choice: Option<&str>) -> bool {
    set(resolve(choice, system_languages()))
}

/// The file of a platform's own words (`-this-computer`, `-os.kind`). A bundle holds the platform
/// Trek runs on's, as `trek_words::os()` says (which tests can set to another).
pub fn os_file(os: Os) -> &'static str {
    match os {
        Os::Mac => "os-mac.ftl",
        Os::Windows => "os-windows.ftl",
        Os::Linux => "os-linux.ftl",
    }
}

/// One bundle per language and platform, each built the first time it's asked for.
static BUNDLES: OnceLock<Vec<[OnceLock<FluentBundle<FluentResource>>; 3]>> = OnceLock::new();

fn bundle(i: usize) -> &'static FluentBundle<FluentResource> {
    let all = BUNDLES.get_or_init(|| {
        LANGUAGES
            .iter()
            .map(|_| [OnceLock::new(), OnceLock::new(), OnceLock::new()])
            .collect()
    });
    let os = trek_words::os();
    let slot = match os {
        Os::Mac => 0,
        Os::Windows => 1,
        Os::Linux => 2,
    };
    all[i][slot].get_or_init(|| build(&LANGUAGES[i], os))
}

/// One language's messages, parsed from its files. A file that doesn't parse adds the messages
/// that did, and says what didn't in the log (the catalog's tests keep that from shipping).
fn build(language: &Language, os: Os) -> FluentBundle<FluentResource> {
    let id: LanguageIdentifier = language.code.parse().unwrap_or_default();
    let mut bundle = FluentBundle::new_concurrent(vec![id]);
    // gpui lays text out left to right with no bidi reordering, so the isolation marks would do
    // nothing but risk showing as boxes.
    bundle.set_use_isolating(false);
    let files = FILES.iter().filter(|(lang, name, _)| {
        *lang == language.code && (!name.starts_with("os-") || *name == os_file(os))
    });
    for (lang, name, text) in files {
        let resource = match FluentResource::try_new(text.to_string()) {
            Ok(r) => r,
            Err((r, errors)) => {
                tracing::warn!("{lang}/{name}: {} parse errors", errors.len());
                r
            }
        };
        if let Err(errors) = bundle.add_resource(resource) {
            tracing::warn!("{lang}/{name}: {errors:?}");
        }
    }
    bundle
}

/// An argument to a message: text or a number (which picks a plural form).
pub struct Arg<'a>(FluentValue<'a>);

impl<'a> From<&'a str> for Arg<'a> {
    fn from(s: &'a str) -> Self {
        Arg(FluentValue::from(s))
    }
}

impl<'a> From<&'a String> for Arg<'a> {
    fn from(s: &'a String) -> Self {
        Arg(FluentValue::from(s.as_str()))
    }
}

impl From<String> for Arg<'_> {
    fn from(s: String) -> Self {
        Arg(FluentValue::from(s))
    }
}

impl<'a> From<std::borrow::Cow<'a, str>> for Arg<'a> {
    fn from(s: std::borrow::Cow<'a, str>) -> Self {
        Arg(FluentValue::from(s))
    }
}

macro_rules! number_args {
    ($($t:ty),*) => {$(
        impl From<$t> for Arg<'_> {
            fn from(n: $t) -> Self {
                Arg(FluentValue::from(n))
            }
        }
    )*};
}
number_args!(i8, i16, i32, i64, u8, u16, u32, u64, usize, isize, f32, f64);

/// The message `key` in the current language.
pub fn text(key: &str) -> String {
    format(key, None)
}

/// The message `key` in the current language, with its arguments.
pub fn text_with(key: &str, args: &[(&str, Arg<'_>)]) -> String {
    format(key, Some(&arguments(args)))
}

fn arguments<'a>(args: &[(&'a str, Arg<'a>)]) -> FluentArgs<'a> {
    let mut fluent = FluentArgs::with_capacity(args.len());
    for (name, value) in args {
        fluent.set(*name, value.0.clone());
    }
    fluent
}

/// The message `key` in English, whatever the current language: for what isn't shown to the
/// user (a log line, an id).
pub fn english_text(key: &str) -> String {
    format_in(0, key, None).unwrap_or_else(|| key.to_string())
}

/// The English search name of a command with arguments, regardless of the UI language.
pub fn english_text_with(key: &str, args: &[(&str, Arg<'_>)]) -> String {
    format_in(0, key, Some(&arguments(args))).unwrap_or_else(|| key.to_string())
}

fn format(key: &str, args: Option<&FluentArgs>) -> String {
    pick(current_index(), key, |i| format_in(i, key, args))
}

/// The text of `key` in language `i`, else in English, else the key itself.
fn pick(i: usize, key: &str, text_in: impl Fn(usize) -> Option<String>) -> String {
    if let Some(text) = text_in(i) {
        return text;
    }
    if i != 0
        && let Some(text) = text_in(0)
    {
        return text;
    }
    tracing::warn!("no text for {key}");
    key.to_string()
}

fn format_in(i: usize, key: &str, args: Option<&FluentArgs>) -> Option<String> {
    let (text, errors) = format_pattern(i, key, args)?;
    if !errors.is_empty() {
        tracing::warn!("{}/{key}: {errors:?}", LANGUAGES[i].code);
    }
    Some(text)
}

/// As [`format_in`], but nothing when the text names an argument that isn't given.
fn format_whole(i: usize, key: &str, args: &FluentArgs) -> Option<String> {
    format_pattern(i, key, Some(args)).and_then(|(text, errors)| errors.is_empty().then_some(text))
}

fn format_pattern(
    i: usize,
    key: &str,
    args: Option<&FluentArgs>,
) -> Option<(String, Vec<FluentError>)> {
    let bundle = bundle(i);
    let pattern = bundle.get_message(key)?.value()?;
    let mut errors = vec![];
    let text = bundle.format_pattern(pattern, args, &mut errors);
    Some((text.into_owned(), errors))
}

/// A message in the current language: `t!("key")`, or `t!("key", name = value, count = n)` with
/// the arguments its text names (`{ $name }`, `{ $count }`).
#[macro_export]
macro_rules! t {
    ($key:literal $(,)?) => {
        $crate::text($key)
    };
    ($key:literal, $($name:ident = $value:expr),+ $(,)?) => {
        $crate::text_with($key, &[$((stringify!($name), $crate::Arg::from($value))),+])
    };
}

/// For tests: each thread keeps its own language and preview switch.
#[cfg(feature = "test-support")]
pub mod test {
    use std::cell::Cell;

    thread_local! {
        pub(crate) static CURRENT: Cell<Option<usize>> = const { Cell::new(None) };
        pub(crate) static PREVIEW: Cell<Option<bool>> = const { Cell::new(None) };
    }

    /// List every language with a catalog on this thread, as `TREK_LANGUAGE_PREVIEW=1` does.
    pub fn preview(on: bool) {
        PREVIEW.with(|p| p.set(Some(on)));
    }
}

#[cfg(test)]
mod tests {
    use super::{Language, pick, pick_language};

    fn language(code: &'static str) -> &'static Language {
        Box::leak(Box::new(Language {
            code,
            name: code,
            english: code,
            ready: true,
        }))
    }

    #[test]
    fn a_system_language_matches_by_its_whole_tag_then_its_base() {
        let listed = [
            language("en"),
            language("pt-BR"),
            language("pt-PT"),
            language("de"),
        ];
        let code = |tags: &[&str]| pick_language(&listed, tags.iter().copied()).map(|l| l.code);
        assert_eq!(code(&["pt-PT"]), Some("pt-PT"));
        assert_eq!(code(&["pt_PT.UTF-8"]), Some("pt-PT"));
        assert_eq!(code(&["pt-BR"]), Some("pt-BR"));
        assert_eq!(code(&["de-AT"]), Some("de"));
        assert_eq!(code(&["xx-YY", "de-CH"]), Some("de"));
        assert_eq!(code(&["xx", ""]), None);
    }

    #[test]
    fn a_key_the_language_lacks_comes_in_english_then_as_itself() {
        let only_english = |i: usize| (i == 0).then(|| "General".to_string());
        assert_eq!(pick(1, "settings-page-general", only_english), "General");
        let both = |i: usize| Some(if i == 0 { "General" } else { "Allgemein" }.to_string());
        assert_eq!(pick(1, "settings-page-general", both), "Allgemein");
        assert_eq!(pick(1, "no-such-key", |_| None), "no-such-key");
    }
}
