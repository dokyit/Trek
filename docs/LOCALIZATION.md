# Trek in other languages

How Trek's desktop app shows its words in the user's language, and how to add or change a
translation.

## The catalog

Trek's words are [Fluent](https://projectfluent.org) messages in `crates/trek-i18n/locales/<language>/*.ftl`,
one file per area of the app, embedded in the binary. Code asks for one by its key:

```rust
use trek_i18n::t;

t!("settings-general-agent")              // "Agent"
t!("settings-general-settle-days", days = 3) // "3 days"
```

A text Trek saves, a thread's notice or error, is a `Said`: `said!("notice-restarted", agent = name)`
keeps its English beside the message, so the transcript shows it in the language Trek is in then,
while recaps, exports, phones and earlier builds read the English. An argument can be another
`Said`. Two follow each other with `.and(" ", …)`, and `anyhow!(said!(…))` carries one through an
error (`Said::of` reads it back). It never says `{ -this-computer }`: another computer may show it.

- **Keys** are lowercase with dashes, area first: `settings-general-agent-note`.
- **Arguments** are named (`{ $model }`); a number picks the language's plural form.
- **Fallback.** A key a language lacks shows in English.
- **Platform words.** Each language has `os-mac.ftl`, `os-windows.ftl` and `os-linux.ftl` with the
  same terms (`-this-computer`, `-the-computer`, `-tray-icon`, `-os.kind`); only the running
  platform's is loaded. A message says `{ -this-computer }`, or selects on `{ -os.kind -> … }`.
  A language that inflects may give a term variants and pick one: `{ -this-computer(case: "dat") }`.
- **Key glyphs.** A message with ⌘ or ⌥ goes through `keys::shared` after `t!`, as any key glyph does.
- **Not translated:** what agents read (prompts, tool descriptions), logs, and ids. A thing's
  stable English name that links or tests use (a Settings page's slug) stays as it is; the
  translated name is a separate function.

Agents answer in whatever language the user writes to them; the setting changes Trek's own words.

## The setting

Settings › General › Language: **Same as system** (the default) or a language, each listed in its
own name. Same as system takes the first of the system's preferred languages Trek lists, matched
by its whole tag (`pt-BR`) and else by its base language (`de-AT` is `de`), else English. A change
shows in every window at once and rebuilds the menu bar.

A language is listed when `ready` in `LANGUAGES` (`crates/trek-i18n/src/lib.rs`), which its
tests allow only once it has every key and every main screen (`SCREENS`) reads from the catalog.
The row is hidden while English is the only language
listed. `TREK_LANGUAGE_PREVIEW=1` lists every language that has a catalog, for checking a
translation in progress.

## Fonts and scripts

Text in Chinese, Japanese, Korean, Cyrillic and Devanagari draws through the system's font
fallback: CoreText on a Mac, DirectWrite on Windows, fontconfig on Linux (which needs Noto CJK and
Noto Devanagari installed). Layout is left to right; Fluent's bidi isolation marks are off.

## Translating

- Trek's voice in every language: plain, short, active sentences; "you" for the user. Keep lines
  about as long as English: Settings rows and buttons don't grow to fit.
- Names in `locales/NAMES.txt` stay as they are (Trek, Basecamp, Muse, agent names, Mac).
- Each language's `GLOSSARY.md` has the agreed words for Trek's own terms (thread, agent, steer,
  queue, settle, worktree) and the register to use.

## The checks

`cargo test -p trek-i18n` checks, for every language with a catalog:

- every file parses, and no key is there twice;
- every `t!` key in the code is in English, given the arguments its English text uses;
- every English key is used somewhere;
- a translation has no key English lacks, and the same placeholders as English;
- a message or term another one names (`{ settings-page-models }`) is in the same language;
- the three platform files have the same terms;
- a listed language has every key;
- names from `NAMES.txt`, and key glyphs, come through a translation unchanged.

## Adding a language

1. Add it to `LANGUAGES` with `ready: false`, and make `locales/<code>/` with the three platform
   files and a `GLOSSARY.md`.
2. Translate each English file into a file of the same name.
3. Check it with `TREK_LANGUAGE_PREVIEW=1`: Settings, a thread, and the longest rows for clipping.
4. Set `ready: true` once it has every key English has (`listed_languages_are_complete`) and
   every screen in `SCREENS` (`crates/trek-i18n/src/lib.rs`) is marked `in_catalog`. A test
   refuses a ready language before that: with a screen still in English, a system set to the
   language would show a mostly English Trek. Moving a screen to the catalog sets its
   `in_catalog`.
