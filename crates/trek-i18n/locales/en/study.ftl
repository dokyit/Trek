## Kinds of session

study-kind-learn = Learn
study-kind-practice = Practice
study-kind-quiz = Quiz
study-kind-solve = Solve
study-kind-research = Research
study-kind-read = Read
study-kind-book = Book
study-kind-lesson = Lesson

## Study's pages

study-back = Back to Study
study-back-tip = Back to Study (Esc)
study-learn-more = Learn more
study-count-ideas = { $count ->
    [one] 1 idea
   *[other] { $count } ideas
}
study-count-links = { $count ->
    [one] 1 link
   *[other] { $count } links
}
study-count-cards = { $count ->
    [one] 1 card
   *[other] { $count } cards
}
study-count-practised = { $count } practised
study-count-due = { $count } due
study-count-learning = { $count } learning
study-count-new = { $count } new
study-count-missed = { $count ->
    [one] 1 missed question
   *[other] { $count } missed questions
}
study-interval-months = { $count }mo
study-interval-years = { $count }y
study-interval-years-tenths = { $years }.{ $tenths }y
study-card-question = Q
study-card-answer = A

## A map

study-mark-new = New
study-mark-learning = Learning
study-mark-solid = Solid
study-mark-due = Due
study-mark-bare = No cards
study-map-practise = Practise
study-map-practise-count = Practise { $count }
study-map-practise-tip = Problems on this map, or on the ideas you tick
study-map-pick-idea = Practise this one
study-map-open-file = Open the map's file
study-map-legend-how = Click an idea for what it rests on; tick ideas to practise them
study-map-empty = This map has no ideas in it yet. A Learn session adds them as it teaches.
study-memory-solid = Solid · { $percent }% likely to come to mind now
study-memory-due = Due for review
study-memory-learning = Learning: back in minutes
study-memory-new = Has cards, not reviewed yet
study-memory-none = No recall cards yet
study-idea-rests-on = Rests on
study-idea-leads-to = Leads to
study-idea-cards = Recall cards
study-idea-practice = Practice
study-idea-taught-in = Taught in
study-idea-practise = Practise this
study-outcome-solved = solved
study-outcome-hints = solved with hints
study-outcome-moved-on = moved on
study-outcome-gave-up = gave up
study-outcome-not-yet = not yet
study-attempt-hint = hint R{ $rung }

## A book

study-book-progress = { $read } of { $total } chapters read
study-book-ask = Ask about this chapter
study-book-open-folder = Open the book's folder
study-book-chapter-unwritten = Not written yet: ask the book's session to write this chapter
study-book-empty = No chapter is written yet. The Book session writes them one at a time.
study-book-read-next = Read · next chapter
study-book-mark-read = Mark as read
study-book-next = Next chapter
study-book-missing = This book isn't in the study folder any more.
study-book-cards-note = { $count } cards · click one to turn it over

## Review

study-review = Review
study-review-of = Review · { $deck }
study-review-start = Review
study-review-place = { $place } of { $total }
study-review-none-left = Nothing left for today
study-review-menu = Review settings and export
study-review-remember = Remember
study-review-fewer = { $percent }% (fewer reviews)
study-review-more = { $percent }% (more reviews)
study-review-new-per-day = { $count } new cards a day per map
study-review-a-day = { $count } a day
study-review-export = Export to Anki…
study-review-card-new = { $card } · new
study-rate-again = Again
study-rate-hard = Hard
study-rate-good = Good
study-rate-easy = Easy
study-review-show-answer = Show answer
study-review-space = Space
study-option-true = True
study-option-false = False
study-review-missed = Missed in a quiz · { $topic }
study-review-right = Right this time.
study-review-wrong = Not yet: it comes back in ten minutes.
study-review-next = Next
study-review-nothing = Nothing to review right now
study-review-finished = That's everything for now
study-review-nothing-note = Cards come from your maps: the tutor writes a few for each idea it teaches, and Trek brings each back just before you'd forget it.
study-review-finished-note = { $count ->
    [one] 1 card reviewed. Each comes back just before you'd forget it.
   *[other] { $count } cards reviewed. Each comes back just before you'd forget it.
}
study-export-none = No cards to export yet
study-exported = { $count ->
    [one] 1 card saved for Anki: File › Import in Anki
   *[other] { $count } cards saved for Anki: File › Import in Anki
}
study-export-failed = Couldn't save the cards: { $error }

## Study's home

study-tab-maps = Maps
study-tab-sessions = Sessions
study-tab-notebook = Notebook
study-tab-books = Books
study-tab-plan = Plan
study-tab-progress = Progress
study-learner-switch-failed = Couldn't switch learner: { $error }
study-learner-name = Their name
study-learner-add-failed = Couldn't add { $name }: { $error }
# Who studies here: a menu of people, each with a study folder of their own.
study-learners = Learners
study-learners-tip = Who's studying: each learner has a study folder of their own
study-learner-add = Add a learner…
study-learner-about = About { $name }
study-folder = Study folder
study-folder-tip = Your maps, notebook, books, notes about you, and sources to learn from
study-add-files = Files or folders
study-add-files-tip = Notes, PDFs, photos, problem sheets or a whole folder. Links can go in the text.
study-add-note = A note
study-add-note-tip = Give the tutor one of your Trek notes
study-talk = Talk
study-talk-tip = Say it instead: your words go into the box above
study-file-note = Trek note
study-files-title = From your study folder
study-files-included = { $count } included
study-files-more = { $count } more
study-files-fewer = Fewer
study-count-retry = { $count } to retry
# $time is how long until the next cards are due: `time-hours`, `time-days`.
study-review-done-until = All done · more in { $time }
study-review-done-today = All done for today
# Under the number of cards due, in a column 40 px wide.
study-review-due-label = due
study-review-why = Recall what you learned, just before you'd forget it
study-continue-on-map = { $count ->
    [one] 1 idea on your map
   *[other] { $count } ideas on your map
}
study-continue = Continue
study-today = Today
study-today-plan = On the plan today: { $tasks }

## Its maps

study-maps-empty = Each Learn session leaves a map of what you learned: the ideas, what each rests on, and cards to recall them by. They show here.
study-map-notes = Map my notes
study-map-notes-tip = A Learn session that turns the notes and files you've ticked into a map
study-map-notes-none = Tick the notes or files to map first, under the box above.
study-maps-how = Open a map to see how its ideas connect; tick one to build the next session on it
study-count-solid = { $count } solid
study-map-use = Build the next session on this map
study-map-open = Open the map

## Its sessions, notebook and books

study-sessions-empty = Each session opens as a thread in the sidebar and is listed here.
study-notebook-empty = Session summaries, research reports, worked solutions and the answers you keep (Save to notebook, under any answer in a session) collect here.
study-notebook-all = All
study-entry-summary = Summary
study-entry-ideas = Ideas
study-entry-solve = Worked solution
study-entry-saved = Saved
study-entry-video = Video lesson
study-podcast = Podcast
study-book-write = Write a book
study-books-empty = A Book session writes a book for you, a chapter at a time, with quizzes, flash cards and demos to work through. Say what it should teach and who it's for.
study-book-read-count = { $read } of { $total } read

## The study plan

study-plan-add = Add a task, e.g. Past paper by Friday
study-plan-add-failed = Couldn't add it to the plan: { $error }
study-plan-todo = To do
study-plan-doing = Doing
study-plan-done = Done
study-plan-reviews-due = { $count ->
    [one] 1 review due
   *[other] { $count } reviews due
}
study-plan-day-empty = Nothing planned
study-plan-calendar = Add to calendar
study-plan-calendar-tip = Save the plan and the days reviews fall due as a calendar file, and open it
study-plan-calendar-failed = Couldn't write the calendar: { $error }
study-plan-calendar-how = Next two weeks · dots are plans, numbers are reviews due
study-plan-by = by { $date }
# $weekday is `time-weekday`, $month `time-month`.
study-plan-date = { $weekday } { $day } { $month }
study-plan-move = Move to { $column }

## Progress

# This one and the next three stand under their number.
study-progress-streak = day streak
study-progress-week = reviews this week
study-progress-month = sessions this month
study-progress-solid = ideas held solid
study-report = Progress report
study-report-tip = A page for a parent or teacher: what was studied, how well it's held, and what's next
study-report-failed = Couldn't write the report: { $error }
study-about = About you
study-about-tip = What the tutor knows about you: goals, background, how you learn, and a line for each session
study-progress-activity = Twelve weeks: sessions, reviews and problems each day
study-progress-maps = How well each map is held
study-count-no-cards = { $count } ideas, no cards yet

## Before a first session

study-first-time = Learn starts from what you already know; Practice and Quiz test it; Solve, Research, Read, Book and Lesson make things to learn from. Each session opens as a thread in the sidebar and leaves a map of what you learned, with cards to review so it stays.
study-cards-off = Study asks its questions in cards, and cards are off.
study-cards-turn-on = Turn on Interactive artifacts
study-no-agent = Study needs an agent that can read files, and none is signed in.
study-agents-open = Open Agents settings

## A session's options

study-count-questions = { $count ->
    [one] 1 question
   *[other] { $count } questions
}
study-difficulty-any = Any difficulty
study-difficulty-easy = Easy
study-difficulty-medium = Medium
study-difficulty-hard = Hard
study-type-choice = Multiple choice
study-type-truefalse = True or false
study-type-fill = Fill in the blank
study-type-short = Short answer
study-type-code = Code
study-type-written = Written
study-types-mixed = Mixed types
study-types-count = { $count ->
    [one] 1 type
   *[other] { $count } types
}
study-option-mimic = Like a past paper
study-option-mimic-tip = Questions in the style of a past paper you attach, each labelled with what it's modelled on
study-option-ideas = Ideas
study-option-ideas-tip = New ideas to pursue, each with why it's worth it, instead of a report
study-option-deep = Deeper
study-option-deep-tip = More sub-topics and more sources, so it takes longer
study-option-pages = A page per idea
study-option-pages-tip = An interactive page for each idea as well as the conversation
study-lesson-video = Video
study-lesson-video-narrated = Narrated video
study-lesson-podcast-voices = Two-voice podcast
study-chapters-any = Chapters: the tutor proposes
study-count-chapters = { $count ->
    [one] 1 chapter
   *[other] { $count } chapters
}

## In a session's thread

answer-save-note = Save to notebook
study-trail-planned = { $count } steps planned
study-trail-step = Step { $step } of { $total } · { $label }
study-trail-step-unnamed = Step { $step } of { $total }
study-intro-learn-on = Learn · carrying on with { $map }
# $kind is a kind of session (`study-kind-practice`).
study-intro-on = { $kind } · on { $map }
study-intro-easy = easy
study-intro-medium = medium
study-intro-hard = hard
study-intro-choice = choice
study-intro-truefalse = true or false
study-intro-fill = fill in the blank
study-intro-short = short answer
study-intro-code = code
study-intro-written = written
study-intro-mimic = like the attached paper
study-intro-ideas = research ideas, not a report
study-intro-deep = deep
study-intro-pages = a page for each idea
study-intro-audio = a podcast, not a video
study-sent-answer = Answer
study-sent-result = Result
study-sent-confidence = Confidence
study-sent-status = Status
# What the learner asked the tutor for with their answer: a hint, for one.
study-sent-asking = Asking for
study-sent-working = Working

## Starting a session, and keeping an answer

study-say-what = Say what you want to study.
study-needs-artifacts = Study asks its questions in cards. Turn on Interactive artifacts in Settings › General to start a session.
study-needs-agent = Study needs an agent that can read files. Sign in to one in Settings › Agents.
study-sources-failed = Couldn't add { $files } to the session's sources.
study-saved = Saved to your notebook: { $title }
study-save-failed = Couldn't save it to the notebook: { $error }

## The progress report, a page for a parent or teacher

study-report-title = Study progress
study-report-title-of = Study progress · { $learner }
study-report-date = { $day } { $month ->
    [1] January
    [2] February
    [3] March
    [4] April
    [5] May
    [6] June
    [7] July
    [8] August
    [9] September
    [10] October
    [11] November
   *[12] December
} { $year }
study-report-streak = { $count ->
    [one] day in a row
   *[other] days in a row
}
study-report-sessions = sessions, 12 weeks
study-report-reviews = reviews, 12 weeks
study-report-due-today = cards due today
study-report-missed = missed to retry
study-report-weeks = Last 12 weeks
study-report-heat = Study each day, last 12 weeks
study-report-day = { $date }: { $sessions } sessions, { $reviews } reviews, { $practised } practised
study-report-less = Less
study-report-more = More
study-report-topics = Topics
study-report-no-topics = No topics yet.
study-report-topic = Topic
study-report-ideas = Claims
study-report-solid = Solid
study-report-practised = Practised
study-report-last = Last studied
study-report-and-more = and { $count } more
study-report-recent = Recent sessions
study-report-no-sessions = No sessions yet.
study-report-when = Date
study-report-kind = Kind
study-report-made = Made by Trek from the study folder. Cards ready to review: { $learning } learning, { $due } due, { $new } new.

## A question card, in a session or a book

study-question-guessing = Guessing
study-question-unsure = Unsure
study-question-fairly-sure = Fairly sure
study-question-sure = Sure
study-question-your-code = Your code
study-question-your-answer = Your answer
study-question-your-working = Your working
study-question-your-prediction = Your prediction
study-question-your-thinking = Your thinking
study-question-fill = fill in the blank
study-question-few-lines = a few lines
study-question-write-code = Write your code here
study-question-in-pieces = send it in pieces as you go
study-question-optional = optional · messy is fine
study-question-messy = messy is fine
study-question-ask-problem = What you notice, what you try, where you're stuck…
study-question-ask-predict = What do you expect the next move is, and why?
study-question-ask-why = Why this answer? What made you unsure?
study-question-ask-written = Write your answer, and how you got there.
study-question-ask-thinking = Think out loud: what comes to mind, what you're unsure of.
study-question-stop-dictating = Stop dictating
study-question-no-dictation = Couldn't start dictation: click the mic again.
study-question-how-sure = How sure are you?
study-question-the-answer = The answer
study-question-why = Why
study-question-solution = Model solution
study-question-dont-know = I don't know
study-question-in-thinking = (in my thinking)
study-question-not-given = not given
study-question-think-solved = I think I've solved it
study-question-sent-code = your code
study-question-answered-here = Answered here, not sent
study-question-answered = Answered
study-question-sent = Sent
study-question-sent-once = Sent · keep going
study-question-sent-times = Sent { $count } times · keep going
study-question-not-sent = Couldn't send: copy your working into the composer.
study-question-in-session = Answer it in a session
study-question-hint = Hint
study-question-send-working = Send working
study-question-give-up = Give up
study-question-solved = Solved
study-question-answer = Answer
