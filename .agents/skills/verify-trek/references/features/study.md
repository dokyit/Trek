# Study

## What it does

Study is a screen under Notes for learning anything with an agent as a one-to-one tutor. The agents Trek already runs are the tutor; Trek adds the files, the formats, the arithmetic (spaced-repetition scheduling, grading of keyed questions, progress) and the screens. What was taken from LearnHarness and DeepTutor, and what was left out, is in [study-references.md](study-references.md).

**Eight kinds of session**, picked in the composer's header row (`study::Kind`):

- **Learn** probes what the learner already knows, plans the shortest path to their goal (a `trek-plan` block Trek draws as a flow and tracks as the session's trail), then teaches one step at a time: predict, explain, check. Option: *A page per idea* (an interactive page for each idea).
- **Practice** sets problems that adapt to the learner's working: interleaved, near an 85 % success band, recall, discrimination and composition; hints one rung at a time (R0–R5); outcomes `solved`, `solved with hints`, `moved on`, `gave up`, `not yet` with a miss class, logged in the map. A problem card has **Give up**, which reveals the committed solution.
- **Quiz** asks a set: count (5–20), difficulty, question types (choice, true/false, fill in the blank, short, code, written) and *Like a past paper* (questions in an attached paper's style, each labelled with its source).
- **Solve** works a problem in checked steps (verified by running code or a second agent where it can), then a teach-back check.
- **Research** writes a cited report (or, with *Ideas*, new ideas worth pursuing; *Deeper*: more sub-topics and sources), kept in the notebook.
- **Read** opens the learner's document beside the thread and teaches from it, citing pages as links (`file.pdf#page=12`) that open the PDF at that page in the side Browser.
- **Book** writes a book a chapter at a time into `books/<slug>/` (quizzes, flash cards, demos), read in Trek's book reader.
- **Lesson** makes a narrated video (Manim or HTML frames, the system voice, ffmpeg) or a two-voice podcast into `media/`, played inline.

**Questions are cards.** The tutor writes only the question, as JSON in a `trek-study` block, and Trek draws it as a `trek-html` card (`study::expand_cards`, `study::card`, `crates/trek-core/src/study_card.html`). A question carries its answer key, committed before the learner answers (`answer`, `explanation`, a problem's `solution`), its `type`, `difficulty` and `source`. A keyed choice or true/false is graded on the card at once (✓/✗, the explanation) and the answer says `Result: right` or `Result: wrong (key: C)`; open answers are judged by the tutor. A card not in a thread (a book chapter) grades on its own. Trek reads the block however a model writes it (loose JSON, single-backslash LaTeX, curly quotes, lettered options), draws one card a turn, and shows a card's answer as the learner's bubble (`study::submission_bubble`). The card has where the learner is ("Step 3 of 8"), the options (click, A–D or 1–4), a thinking box with Trek's dictation (`trek.dictate`), how sure they are and "I don't know"; ⌘↩ sends.

**Memory.** Each topic's concept map (`map/<slug>.md`) keeps claims (with what each `needs` and the sessions they came `from`), links, recall cards (`## Cards`: several cues per claim) and practice. **Review** schedules the cards with FSRS-6 per claim (Again / Hard / Good / Easy; learning steps 1 m and 10 m; 20 new a day per map; 90 % retention, 85 or 95 in its menu), in `review.json`. A keyed question answered wrong is filed in `bank.json` and comes back in Review (SM-2) until it's right. **Export to Anki** writes every card as a tab-separated file tagged by map and claim.

**Around the learner.** A notebook (`notebook/`: session summaries, research reports, solutions, quizzes, and any answer kept with **Save to notebook**), the study plan (`tasks.md`: To do / Doing / Done, the next 14 days with reviews due, **Add to calendar** as an `.ics`), progress (a day streak, twelve weeks of activity, how well each map is held, a **Progress report** page for a parent or teacher), **About you** (`learner.md`: goals, background, how they learn, a journal line per session), and **learners**: more than one person studying on one computer, each with a study folder of their own. Every answer has **Read aloud** in the system voice. A **Study partner** bot template studies with the learner from Telegram.

A session is an ordinary thread, in no project, that follows the guide Trek ships (`crates/trek-core/skills/study/SKILL.md`, written to the data folder's `skills/study/`), with the composer's agent and model. It works in the active learner's study folder: `~/Trek/Study` for the first learner (the data folder's `study/` under `TREK_DATA_DIR` or tests), `learners/<slug>/` inside it for the others (`learners.json` says who's active). The folder is a git repository; Trek's own files (`sessions.json`, `review.json`, `bank.json`, `books/*/progress.json`, `reports/`, `study.ics`, `learners/`, `learners.json`) are git-ignored, so a session's changes are only the session's.

## Reach it as a user

Choose **Study** under Basecamp and Notes in the sidebar (⌘⇧U), or "Study" in ⌘K. The page is one centred column (760 pt):

- **Header**: the title (with the learner's name when there are several), **Learners** (`study-learner`: switch, **Add a learner…**, **About <name>**) and **Study folder** (`study-folder`).
- **Composer** (the main composer: `attach`, `send`, `dictate`): the eight kinds (`study-kind`, a segmented control; `("study-kind", n)` in `Kind::ALL` order; the tooltip says what the kind does and the placeholder follows it), and under them the kind's options (`study-options`: `study-opt-count`, `study-opt-difficulty`, `study-opt-types`, `study-opt-mimic`, `study-opt-ideas`, `study-opt-deep`, `study-opt-pages`, `study-opt-medium`, `study-opt-chapters`). Options ride in the first message as one line ("Options: 10 questions · hard · …") and show on the session's intro.
- **Material** (`study-context`): **Files or folders** (`study-add-files`), **A note** (`study-add-note`), **Talk** (`study-talk`), and the study folder's files and chosen notes as cards to tick (`study-library`, `study-source-<n>`, `study-note-<n>`, `study-library-more`).
- **Today** (`study-today`): **Review** (`study-review-today`: the number due in ember, new and to-retry counts, **Review** `study-review-start`; with none due, when the next are) and the latest session (`study-session-<thread id>`, **Continue** `study-continue`); what's on the plan today (`study-today-plan`).
- **Tabs** (`study-tabs`, `("study-tab", n)`): **Maps** (`study-maps`: a card each `study-map-<n>` with a small picture of its ideas `study-map-thumb-<n>`, coloured by how well they're held, **Learn more** / **Practise** / **Review** `study-map-review-<n>`, the tick `study-use-map-<n>`; **Map my notes** `study-map-notes`), **Sessions** (`study-sessions`), **Notebook** (`study-notebook`, filter `study-notebook-kind`, rows `study-entry-<n>` open in the editor), **Books** (`study-books`, cards `study-book-card-<n>`; empty: **Write a book**), **Plan** (`study-plan`: columns, the input `study-plan-add`, tasks `study-task-<n>` with move and remove on hover, the calendar `study-calendar` with days `study-day-<n>`, **Add to calendar** `study-plan-ics`) and **Progress** (`study-progress`: tiles, `study-activity`, a strength bar per map, **Progress report** `study-report`, **About you** `study-about`). Before the first session or map, one quiet line (`study-how`) instead.

Pages (`Route::StudyPage`), each with a back button and Esc:

- **Review** (`study-review`): the card (`study-review-card`), **Show answer** (`study-show-answer`, Space), the answer (`study-review-answer`), the ratings with their next intervals (`study-ratings`, `("study-rate", 0..3)`, keys 1–4), what's left (`study-review-left`), the menu (`study-review-menu`: retention, new a day, **Export to Anki**). A missed question comes as its card again (`study-missed-card`, options `("study-missed-opt", n)`, `study-missed-next`). Done: `study-review-done`.
- **Map** (`study-map-page`): the ideas laid out left to right by what they need (`study-map-trail`, `("study-claim", n)`), a dot each for how well it's held (legend `study-map-legend`; ember only for due), an idea's detail (`study-claim-detail`: rests on, leads to, recall cards, practice, sessions it was taught in `study-claim-session-<n>`, **Practise this**), ticks to practise chosen ideas (`study-pick-claim-<n>` then **Practise**), **Learn more**, **Review**, **Open as text** (`study-map-text`).
- **Book** (`study-book`): chapters with read ticks (`study-book-chapters`, `study-chapter-<n>`, `study-chapter-read-<n>`), the chapter (`study-book-page`: cards graded on the card, `trek-cards` blocks as cards that turn over), **Read · next chapter** (`study-book-done`), **Ask about this chapter** (`study-book-ask`), progress (`study-book-progress`).

In a session's thread: the first message shows as what was asked (`study-intro`: kind, options, topic, chips). Over the transcript, once the tutor has planned, the **trail** (`study-trail`): the goal, a segment per step (done, current, ahead) and "Step k of n · label". Under each answer: **Save to notebook** (`save-to-notebook-<ix>`) and **Read aloud**. The composer has no branch, changes or plan chips; with something typed, **Aside** (`study-aside`) asks it in a side chat beside the session that won't give the current question away.

## Reach it with the CLI

```sh
./.agents/skills/verify-trek/scripts/trek-dev open study
./.agents/skills/verify-trek/scripts/trek-dev screenshot study
./.agents/skills/verify-trek/scripts/trek-dev control click study-kind#2      # Quiz
./.agents/skills/verify-trek/scripts/trek-dev control click study-opt-mimic
./.agents/skills/verify-trek/scripts/trek-dev control type "thermodynamics @/path/to/past-paper.pdf"
./.agents/skills/verify-trek/scripts/trek-dev control key enter
./.agents/skills/verify-trek/scripts/trek-dev screenshot study-session --real   # cards are web views
./.agents/skills/verify-trek/scripts/trek-dev control click study-tab#0         # Maps tab, then a map:
./.agents/skills/verify-trek/scripts/trek-dev control click study-map-0
./.agents/skills/verify-trek/scripts/trek-dev control click study-review-start   # from Study: Review
./.agents/skills/verify-trek/scripts/trek-dev control dictate-demo "the chain rule"
```

The mock agent plays the tutor for every kind (it reads the guide at the path the first message names): a probe card, a plan and the first step's prediction card; a quiz's keyed questions; a problem with a solution. Seed the folder to see the rest: a map with `## Cards` in `<data_dir>/study/map/` (`status` prints `data_dir`) gives Review and the map page; `books/<slug>/book.md` plus chapter files gives a book; `notebook/*.md` gives notebook rows; `tasks.md` the plan. Offscreen screenshots don't draw web views (cards, flip cards): use `--real` for those.

## Code

App: `crates/trek-app/src/study.rs` (the home, tabs, options row, trail strip, intro and answer bubbles), `study/review.rs` (Review), `study/map_view.rs` (the map page), `study/constellation.rs` (map pictures and dot colours), `study/book.rs` (book reader, flip cards), `workspace/study.rs` (`start_study_with`, `StudyDraft` with `options`, `study_message_sent` filing wrong answers, `save_to_notebook`, `study_aside`, `is_study_folder`), `workspace.rs` (`Route::StudyPage`), `composer.rs` (kinds and options row, placeholders, Aside), `thread_view.rs` (intro, trail, Save to notebook, Read aloud), `md.rs` (`pdf_page`), `speech.rs`, `study_partner.rs`. Core: `crates/trek-core/src/study.rs` (folder, kinds, options, first message, `Question`, cards, submissions), `study/review.rs` (FSRS-6, queue, bank, Anki), `study/graph.rs` (maps), `study/notebook.rs`, `study/books.rs`, `study/learners.rs`, `study/tasks.rs` (plan, calendar, `.ics`), `study/progress.rs` (activity, strengths, report), `study/plan.rs` (`trek-plan`, trail), `study_card.html` (`study_card_test.js` runs it in node), `skills/study/SKILL.md` (the method), `bots/partner.rs`; `crates/trek-agents/src/mock.rs` (`Tutor`). Tests: `crates/trek-app/tests/study.rs`, `trek-core` `study::tests` and its submodules' tests.

## Verify

Study opens from the sidebar and ⌘⇧U with the composer focused. Each kind starts "<Kind> · <topic>" in the study folder with its options line. A map with cards puts a due count on Today; Review shows a card, its answer, four ratings with intervals, and writes `review.json`. A map's card opens its picture; clicking an idea shows its detail; ticking ideas and Practise starts "Practice · <map> (c1, …)". A keyed card answered wrong lands in `bank.json` and comes back in Review. A book opens to its last chapter and ticks chapters read. Save to notebook lists the answer under Notebook. A task typed under Plan is in `tasks.md`; Add to calendar writes `study.ics`. A second learner's sessions work in `learners/<slug>/`. A `#page=` citation opens the PDF at that page in the Browser. Check Paper and Night: ember only on what's due and on Send.
