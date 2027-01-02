//! The languages a take can be dictated in. Left alone, dictation works the language out: the
//! on-device engine (`local`) guesses it from the take's first words, and Apple's and Windows'
//! own recognizers, which can't guess, take the system's. A language chosen in Settings
//! (`speak_in`) is used as it is, on every engine.

use std::sync::Mutex;

/// A language, by its tag ("de") and its own name for itself ("Deutsch").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tongue {
    pub code: &'static str,
    pub name: &'static str,
}

/// Whisper's languages, in its own order (the speech model's ids, 0 to 98), by the tags systems
/// use. Apple's recognizers and Windows' know some of them, and none besides but a few they're
/// not asked for here.
#[rustfmt::skip]
pub const ALL: [Tongue; 99] = {
    const fn t(code: &'static str, name: &'static str) -> Tongue { Tongue { code, name } }
    [
        t("en", "English"), t("zh", "中文"), t("de", "Deutsch"), t("es", "Español"), t("ru", "Русский"),
        t("ko", "한국어"), t("fr", "Français"), t("ja", "日本語"), t("pt", "Português"), t("tr", "Türkçe"),
        t("pl", "Polski"), t("ca", "Català"), t("nl", "Nederlands"), t("ar", "العربية"), t("sv", "Svenska"),
        t("it", "Italiano"), t("id", "Bahasa Indonesia"), t("hi", "हिन्दी"), t("fi", "Suomi"), t("vi", "Tiếng Việt"),
        t("he", "עברית"), t("uk", "Українська"), t("el", "Ελληνικά"), t("ms", "Bahasa Melayu"), t("cs", "Čeština"),
        t("ro", "Română"), t("da", "Dansk"), t("hu", "Magyar"), t("ta", "தமிழ்"), t("no", "Norsk"),
        t("th", "ไทย"), t("ur", "اردو"), t("hr", "Hrvatski"), t("bg", "Български"), t("lt", "Lietuvių"),
        t("la", "Latina"), t("mi", "Māori"), t("ml", "മലയാളം"), t("cy", "Cymraeg"), t("sk", "Slovenčina"),
        t("te", "తెలుగు"), t("fa", "فارسی"), t("lv", "Latviešu"), t("bn", "বাংলা"), t("sr", "Српски"),
        t("az", "Azərbaycan"), t("sl", "Slovenščina"), t("kn", "ಕನ್ನಡ"), t("et", "Eesti"), t("mk", "Македонски"),
        t("br", "Brezhoneg"), t("eu", "Euskara"), t("is", "Íslenska"), t("hy", "Հայերեն"), t("ne", "नेपाली"),
        t("mn", "Монгол"), t("bs", "Bosanski"), t("kk", "Қазақ тілі"), t("sq", "Shqip"), t("sw", "Kiswahili"),
        t("gl", "Galego"), t("mr", "मराठी"), t("pa", "ਪੰਜਾਬੀ"), t("si", "සිංහල"), t("km", "ខ្មែរ"),
        t("sn", "ChiShona"), t("yo", "Yorùbá"), t("so", "Soomaali"), t("af", "Afrikaans"), t("oc", "Occitan"),
        t("ka", "ქართული"), t("be", "Беларуская"), t("tg", "Тоҷикӣ"), t("sd", "سنڌي"), t("gu", "ગુજરાતી"),
        t("am", "አማርኛ"), t("yi", "ייִדיש"), t("lo", "ລາວ"), t("uz", "Oʻzbekcha"), t("fo", "Føroyskt"),
        t("ht", "Kreyòl ayisyen"), t("ps", "پښتو"), t("tk", "Türkmençe"), t("nn", "Nynorsk"), t("mt", "Malti"),
        t("sa", "संस्कृतम्"), t("lb", "Lëtzebuergesch"), t("my", "မြန်မာ"), t("bo", "བོད་སྐད་"), t("fil", "Filipino"),
        t("mg", "Malagasy"), t("as", "অসমীয়া"), t("tt", "Татар"), t("haw", "ʻŌlelo Hawaiʻi"), t("ln", "Lingála"),
        t("ha", "Hausa"), t("ba", "Башҡорт"), t("jv", "Basa Jawa"), t("su", "Basa Sunda"),
    ]
};

/// The tag's language without its region or script ("pt-BR" and "pt_PT": "pt"), in the tags of
/// [`ALL`]: Norwegian Bokmål is "no", and the tags some languages used to have are their new ones.
pub fn base(tag: &str) -> &str {
    match tag.split(['-', '_', '@', '.']).next().unwrap_or_default() {
        "nb" => "no",
        "iw" => "he",
        "in" => "id",
        "tl" => "fil",
        "jw" => "jv",
        "ji" => "yi",
        "yue" | "cmn" => "zh",
        base => base,
    }
}

/// The language `tag` names, if it's one of [`ALL`].
pub fn by_tag(tag: &str) -> Option<Tongue> {
    let base = base(tag);
    ALL.into_iter().find(|t| t.code == base)
}

/// Whisper's id for the language `tag` names.
pub fn whisper_id(tag: &str) -> Option<i32> {
    let base = base(tag);
    ALL.iter().position(|t| t.code == base).map(|i| i as i32)
}

/// The languages a recognizer has, given the tags it has them by ("de-AT", "de-DE"): each once.
#[cfg_attr(target_os = "linux", allow(dead_code))]
pub(crate) fn named(tags: &[String]) -> Vec<Tongue> {
    let has = |t: &Tongue| tags.iter().any(|tag| base(tag) == t.code);
    ALL.into_iter().filter(has).collect()
}

/// `known` in the order Settings lists it: the languages the `system` is set to first, then the
/// rest by their own names.
pub fn listed(mut known: Vec<Tongue>, system: &[String]) -> Vec<Tongue> {
    known.sort_by_cached_key(|t| {
        let own = system.iter().position(|tag| base(tag) == t.code);
        (own.unwrap_or(usize::MAX), t.name.to_lowercase())
    });
    known
}

/// What Settings has chosen; `None` leaves it to the recognizer, or to the system.
static CHOSEN: Mutex<Option<String>> = Mutex::new(None);

/// Dictate in `tag`'s language from the next take on, or work it out again (`None`). A tag that
/// names no language here counts as none.
pub fn speak_in(tag: Option<&str>) {
    if let Ok(mut chosen) = CHOSEN.lock() {
        *chosen = tag.and_then(by_tag).map(|t| t.code.to_string());
    }
}

/// The language chosen for dictation, by its tag.
pub fn chosen() -> Option<String> {
    CHOSEN.lock().ok().and_then(|c| c.clone())
}

/// `code` as a system names it, region and all ("pt" is "pt-BR" or "pt-PT"): as one of the
/// `system`'s own languages has it, else as most of its speakers write it where that matters to a
/// recognizer, else as it is.
pub fn regional(code: &str, system: &[String]) -> String {
    if let Some(own) = system.iter().find(|tag| base(tag) == code) {
        return own.clone();
    }
    match code {
        "de" => "de-DE",
        "en" => "en-US",
        "es" => "es-ES",
        "fr" => "fr-FR",
        "it" => "it-IT",
        "nl" => "nl-NL",
        "no" => "nb-NO",
        "pt" => "pt-BR",
        "zh" => "zh-CN",
        code => code,
    }
    .to_string()
}

/// `code` as one of the tags a recognizer has (`known`), for one that takes nothing but its own: the
/// [`regional`] one where it has it, else its first of that language.
#[cfg(any(windows, test))]
pub(crate) fn among(code: &str, system: &[String], known: &[String]) -> String {
    let wanted = regional(code, system);
    if known.contains(&wanted) {
        return wanted;
    }
    let first = known.iter().find(|tag| base(tag) == code);
    first.cloned().unwrap_or(wanted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_system_tag_names_its_language() {
        for (tag, code) in [
            ("en-US", "en"),
            ("pt_BR", "pt"),
            ("zh-Hant-TW", "zh"),
            ("nb-NO", "no"),
            ("fil-PH", "fil"),
            ("iw", "he"),
            ("de_DE.UTF-8", "de"),
        ] {
            assert_eq!(by_tag(tag).map(|t| t.code), Some(code), "{tag}");
        }
        assert_eq!(by_tag("tlh"), None, "Klingon");
        assert_eq!(by_tag(""), None);
    }

    #[test]
    fn a_chosen_language_is_heard_as_the_system_has_it() {
        let system = ["en-GB".to_string(), "pt-PT".to_string()];
        assert_eq!(regional("pt", &system), "pt-PT");
        assert_eq!(regional("en", &system), "en-GB");
        assert_eq!(regional("de", &system), "de-DE", "not a Swiss recognizer");
        assert_eq!(regional("ja", &system), "ja");

        let known = ["de-DE", "es-MX", "ja-JP", "pt-BR"].map(String::from);
        let among = |code| among(code, &system, &known);
        assert_eq!(among("de"), "de-DE");
        assert_eq!(among("ja"), "ja-JP");
        assert_eq!(among("pt"), "pt-BR", "theirs isn't one it has");
        assert_eq!(
            among("fi"),
            "fi",
            "asked for all the same, so Windows says what's missing"
        );
    }

    #[test]
    fn a_recognizers_tags_name_each_language_once() {
        let tags = ["de-AT", "nb-NO", "de-DE", "yue-CN", "zh-TW", "wuu-CN"].map(String::from);
        let codes: Vec<&str> = named(&tags).iter().map(|t| t.code).collect();
        assert_eq!(codes, ["zh", "de", "no"]);
    }

    #[test]
    fn the_systems_languages_are_listed_first() {
        let system = ["ja-JP".to_string(), "en-GB".to_string()];
        let listed = listed(ALL.to_vec(), &system);
        let codes: Vec<&str> = listed.iter().map(|t| t.code).collect();
        assert_eq!(codes[..3], ["ja", "en", "af"], "then by name");
        assert_eq!(listed.len(), ALL.len());
    }

    #[test]
    fn every_language_has_one_tag_and_a_name() {
        for (i, t) in ALL.iter().enumerate() {
            assert_eq!(whisper_id(t.code), Some(i as i32), "{}", t.code);
            assert!(!t.name.trim().is_empty());
        }
        assert_eq!(
            whisper_id("en"),
            Some(0),
            "no default of English hides here"
        );
    }
}
