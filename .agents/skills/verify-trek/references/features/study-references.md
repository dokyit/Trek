# Study: what LearnHarness and DeepTutor do, against Trek

Toby asked (2026-12-04) to make Study better by comparing it with two projects and taking their techniques:

- **LearnHarness** (github.com/amosblomqvist/learnharness, the "learning harness" in the r/BestGitHubRepos post `1y3dphp`), AGPL-3.0. Ideas only: no code or prompt text was copied.
- **DeepTutor** (github.com/HKUDS/DeepTutor, v1.7.5), Apache-2.0, © 2025 Data Intelligence Lab, The University of Hong Kong. Ideas taken; Trek's code is its own.

Trek's rule for this work: the agents Trek already runs are the tutor; Trek adds the files, the formats, the arithmetic (scheduling, keyed grading, progress) and the screens. DeepTutor's own lesson says the same: the model decides what to teach, deterministic code decides mastery, scheduling and grading.

"Before" is Study as of `83f7f593` (main, 2026-12-03). "Now" is this branch.

## Teaching method

| Technique | LearnHarness | DeepTutor | Trek before | Trek now |
|---|---|---|---|---|
| Probe the edge of what the learner knows, binary-search style | Prober agent, floor/ceiling per strand | Intake form, probe-first option | **Has** (guide, MC cards) | Has |
| Minimal dependency plan the learner approves | Mermaid DAG, live "lesson map" | Outline as a contract, preview → commit | **Has** (trek-viz flow) | `trek-plan` block: drawn as the flow and tracked |
| Plan shown beside the lesson, current step marked | Plan marginalia, current node glows | Outline sidebar with mastery | **Missing** | **Trail** over the session's transcript: done / current / ahead |
| Predict → teach → check, one reasoning step per check | Core loop | Study mode with checks | **Has** | Has; guide adds foundations, motivation, no meta-narration |
| Confidence, "I don't know", thinking box, dictation | Slider, IDK, thinking, Deepgram | Confidence gate 0.8 on judged answers | **Has** (4 stops, mic) | Has |
| Answer key committed before the learner answers | `answer` committed in the tool call | Expected answers kept server-side | **Missing** | `answer`, `explanation`, `solution` in the card; keyed choices graded on the card |
| Distractors that name real misconceptions | Written rules | Per-type rules | **Partly** (guide) | Guide: one misconception per wrong option, shuffled |
| Misconception repair, open re-planning | Prompt | Reviewed outline changes | **Has** (guide) | Has |
| Plain voice, documents not chat, no praise | Voice rules | — | **Partly** | Guide style section |
| Side questions that can't give the answer away | Side thread (no tools) | "Little Tutor" side thread | **Missing** | **Aside** in a session's composer: a side chat beside the session, told not to give the open question away |
| Context compaction that keeps the learner model | Summary with required sections | Learning journal handoff | **Partly** (agent's own) | Journal line per session in `learner.md`, summary in the notebook |

## Practice, questions and memory

| Technique | LearnHarness | DeepTutor | Trek before | Trek now |
|---|---|---|---|---|
| Adaptive practice from inactive recall, interleaved | Doctrine: ~85 % band, 3 modes | Daily practice, weak spots | **Partly** (adapts) | Guide: interleaving, 85 % band, recall / discrimination / composition |
| Hint ladder, one rung per request | R0–R5 | Hints in Mastery Path | **Partly** (smallest nudge) | R0–R5, logged with the outcome |
| Outcomes and miss classes, retests at the end | solved / with hints / moved on / surrendered; 5 miss classes | Mistake capture | **Partly** (solved / with hints / not yet) | All outcomes, rung, miss class in the map's Practice line; **Give up** on the problem card reveals the committed solution |
| Spaced repetition | Flashcards plugin: FSRS-6 per proposition, cues, Again/Hard/Good/Easy, 20 new/day/deck | SM-2 bank of mistakes; retention target in Mastery Path | **Missing** | **Review**: FSRS-6 per claim, several cues per claim (`## Cards`), learning steps 1 m / 10 m, 20 new a day a map, 90 % retention |
| Missed questions come back | — | Question bank, captured from every surface | **Missing** | A keyed question answered wrong is filed automatically and retried in Review (SM-2) |
| Anki export | Community bridge | Notebook flashcards → Anki | **Missing** | **Export to Anki** (tab-separated, tagged by map and claim) |
| Custom quizzes (count, difficulty, type mix) | — | Explore → plan → per-question loop, validation | **Missing** | **Quiz** session: count, difficulty, types; choice, true/false, fill-in, short, code, written |
| Exam-mimicking from a past paper | Bring an outside problem | Mimic Paper | **Missing** | Quiz › **Like a past paper**: questions in the attached paper's style, labelled with their source |
| Judged open answers | Tutor | AI judge with verdict and steps | **Partly** | Verdict line ✅ / ⚠️ / ❌ with what was right and missing |
| Mastery and progress | Deliberately none | Mastery gate, dashboard, reports | **Partly** (map counts) | Per-map strength (solid / due / new) from review state; activity over 12 weeks; **Progress report** for a guardian or teacher |

## Knowledge and sources

| Technique | LearnHarness | DeepTutor | Trek before | Trek now |
|---|---|---|---|---|
| Knowledge graph across sessions | Propositions + chains, provenance per message | Knowledge points, memory graph | **Partly** (Markdown maps) | Maps keep claims, links, cards and practice; claims carry `[from: thread]` |
| Graph view | Full-bleed canvas, clusters by session | Concept graph blocks | **Missing** (map opens as text) | **Map view**: claims laid out by what they need, coloured by memory, detail with links, cards, practice and the sessions they came from |
| Practise chosen claims | "Practice these" from the chains table | — | **Partly** (whole map) | Tick claims in the map view → Practise just those |
| Import notes into the graph | Import notes… | Notebook → Mastery Path | **Partly** (a note as material) | **Map my notes**: a Learn session that turns notes into a map |
| Retrieval over the learner's own documents | PDF reader job, page citations | RAG engines, Immersive Reading | **Partly** (agent reads attached files) | The agent reads `sources/` with its own tools (no embeddings); cites `[p. 12](…#page=12)` |
| Citations you can click | `(p. N)` | `[p.N]` links verified against what was read | **Missing** | A page citation opens the PDF at that page beside the thread |
| Reading beside the document | — | Immersive Reading | **Missing** | **Read** session: the source opens in the side browser at the cited page |
| Research with sources | Research job | Deep Research: outline, parallel sub-topics, numbered citations, partial flag | **Partly** (guide: verify facts) | **Research** session, report saved to the notebook |
| Idea generation | — | Brainstorm (ex-IdeaGen) | **Missing** | Research › **Ideas** |
| Worked solutions with checks | Outside problems solved, mapped | Solve: plan steps, finish-step folding, replan budget, run code to check | **Missing** | **Solve** session: S1…Sn, verified by running code or a second agent, then a teach-back check |
| Notebook | — | Favourites, save-to-notebook from every module, learning notebook | **Missing** | **Notebook**: summaries, reports, solutions, quizzes; **Save to notebook** on any answer in a session |
| Learner memory | Learner model in compaction | 3-layer memory, profile, journal | **Partly** (`learner.md`) | `learner.md` with Goals, Background, How I learn, Journal; **About you** on the Study page |

## Making things

| Technique | LearnHarness | DeepTutor | Trek before | Trek now |
|---|---|---|---|---|
| Diagrams | Mermaid | Mermaid, Chart.js, SVG | **Has** (trek-viz) | Has |
| Precise figures verified by looking | SVG maker renders and looks | Validators + repair | **Partly** | Guide: verify by looking |
| Marked-up crops of the learner's PDFs and photos | Crop + annotate | Source figures | **Missing** | Guide: crop and mark up, every mark on what it names |
| Interactive demos | Tested headlessly | Interactive HTML | **Has** (trek-html) | Guide: test before delivering where possible |
| Guided learning pages per idea | — | Old Guided Learning → Book pages | **Missing** | Learn › **Pages**: an interactive page per idea |
| Books | — | Book engine: chapters of typed blocks, progress | **Missing** | **Book** session writes `books/<slug>/`; the **book reader** shows chapters with quizzes, flashcards, demos and progress |
| Video and audio lessons | — | Manim, narrated video lessons, two-voice podcast | **Missing** | **Lesson** session: narrated video (Manim or HTML frames + system voice + ffmpeg) or a podcast; plays inline |
| Read aloud | Community plugin | Selected-text speech | **Missing** | **Read aloud** on every answer, in the system voice |

## Around the learner

| Technique | LearnHarness | DeepTutor | Trek before | Trek now |
|---|---|---|---|---|
| Study plan board | — | Task Board | **Missing** | **Plan** board (To do / Doing / Done) in `tasks.md`; the tutor adds what to practise |
| Calendar | — | Calendar, .ics export | **Missing** | Next 14 days: tasks and reviews due; **Add to calendar** (.ics) |
| Several learners on one computer, guardian view | — | Learner / guardian accounts, reports | **Missing** | **Learners**: a study folder each, switch on the Study page; progress report per learner |
| Persona bots on chat apps | — | Partners on 15 channels | **Partly** (Trek bots, Telegram) | **Study partner** bot template: studies with you from Telegram |
| Cost and context meter | Stats bar | Usage accounting | **Has** (thread panel) | Has |
| Editable prompts | Every fragment | Skills, personas | **Partly** (guide file in the data folder) | Same |
| Gamification | Avoided on purpose | Streaks on the dashboard | — | A quiet activity strip and streak count; no XP or confetti |

## Left out

On 2026-12-04 Toby chose to build all four big extras (read aloud, books, video lessons, partners / accounts / calendar) and agreed to leave out these, which are platform rather than learning and which Trek covers its own way: DeepTutor's vector RAG engines (LlamaIndex, LightRAG, GraphRAG; Trek's agents read files themselves), provider and model management, multi-user server deployment, the skills marketplace, MarginNote / Kiwix / Obsidian connectors; LearnHarness's plugin API and editable prompt fragments.
