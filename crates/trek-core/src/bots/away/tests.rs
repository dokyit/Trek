use super::*;
use crate::bots::memory;
use chrono::Utc;

const HOUR: i64 = 60 * 60 * 1000;

fn at(s: &str) -> i64 {
    DateTime::parse_from_rfc3339(s).unwrap().timestamp_millis()
}

fn sent(step: Step) -> Sent {
    Sent {
        id: "m".into(),
        bot: "quill".into(),
        host: "studio".into(),
        name: "Studio".into(),
        step,
        times: Times {
            schedule: Schedule::Hours { hours: 1 },
            zone: "UTC".into(),
            last: 10 * HOUR,
        },
        paused: false,
        held: false,
        pause: None,
        word: 0,
        runs: vec![],
        notes: None,
        had: None,
        problem: None,
    }
}

fn says(here: bool, last: i64) -> Said {
    Said {
        here,
        last,
        paused: false,
        held: false,
        problem: None,
        runs: vec![],
        notes: None,
    }
}

fn said(here: bool, last: i64) -> Answer {
    Answer::Said(says(here, last))
}

#[test]
fn a_time_of_day_is_the_one_where_the_schedule_was_made() {
    let mut t = Times {
        schedule: Schedule::Day { hour: 9, minute: 0 },
        zone: "Europe/Berlin".into(),
        last: at("2026-12-01T12:00:00Z"),
    };
    assert_eq!(t.next(), Some(at("2026-12-02T08:00:00Z")));
    // Summer time: 09:00 there is an hour earlier.
    t.last = at("2027-03-27T12:00:00Z");
    assert_eq!(t.next(), Some(at("2027-03-28T07:00:00Z")));
    // A time the change skips is an hour later, once.
    t.schedule = Schedule::Day {
        hour: 2,
        minute: 30,
    };
    assert_eq!(t.next(), Some(at("2027-03-28T01:30:00Z")));
    t.last = at("2027-03-28T01:30:00Z");
    assert_eq!(t.next(), Some(at("2027-03-29T00:30:00Z")));
    // Three weeks shut: one run.
    let now = at("2027-04-20T12:00:00Z");
    assert!(t.due(now));
    t.last = now;
    assert!(!t.due(now + HOUR));
    // A zone nobody knows never runs at some other time.
    t.zone = "Middle/Earth".into();
    assert!(!t.due(i64::MAX / 2) && Times::zone(&t.zone).is_none());
    assert!(Times::zone(&Utc.to_string()).is_some());
}

#[test]
fn a_key_says_whose_it_is_when_the_row_cant_be_read() {
    let id = |s: &str| s.to_string();
    for key in [
        Key::Sent {
            bot: id("b"),
            id: id("1-2"),
        },
        Key::Taken {
            bot: id("b"),
            id: id("1-2"),
        },
        Key::Allowed { device: id("d:1") },
        Key::No {
            id: id("1-2"),
            device: id("d:1"),
        },
    ] {
        assert_eq!(Key::read(&key.text()), Some(key));
    }
    assert_eq!(Key::read("later:b:1"), None);
    assert_eq!(Row::read(""), Row::Unknown);
    assert_eq!(Row::read(r#"{"is":"lent"}"#), Row::Unknown);
    let row = Row::Sent(sent(Step::There));
    assert_eq!(Row::read(&serde_json::to_string(&row).unwrap()), row);
}

#[test]
fn a_last_run_is_never_far_in_the_future() {
    let now = 20 * HOUR;
    let home = |theirs| match sent(Step::Returning).heard(Ask::Back, said(false, theirs), now) {
        Then::Home(h) => h.last,
        _ => panic!("it's home"),
    };
    assert_eq!(home(now + 50 * HOUR), now + CLOCKS_APART);
    // A clock a little ahead ran the one of 09:00 just before 09:00 here: it isn't due again.
    assert_eq!(home(now + 1000), now + 1000);
}

#[test]
fn an_answer_to_an_older_question_says_nothing() {
    // It came back and went again meanwhile, or is on its way back.
    let s = sent(Step::Returning);
    assert_eq!(
        s.heard(Ask::State, said(true, 11 * HOUR), 12 * HOUR),
        Then::Same
    );
    assert_eq!(s.heard(Ask::State, Answer::Missing, 12 * HOUR), Then::Same);
    assert_eq!(
        sent(Step::There).heard(Ask::Take, Answer::Refused("full".into()), 12 * HOUR),
        Then::Same
    );
}

#[test]
fn a_no_leaves_it_where_it_is() {
    let s = sent(Step::Asking);
    assert!(s.step.runs_here());
    assert_eq!(s.heard(Ask::Leave, Answer::Leave(None), 0), Then::Same);
    assert_eq!(
        s.heard(Ask::Leave, Answer::Leave(Some(false)), 0),
        Then::Stayed(Some(said!("bot-schedule-refused", computer = "Studio")))
    );
}

#[test]
fn a_yes_without_a_level_is_for_the_least() {
    let row = Row::read(r#"{"is":"allowed","name":"Laptop","at":1}"#);
    let Row::Allowed { access, .. } = row else {
        panic!("{row:?}")
    };
    use HandHolding::*;
    assert_eq!(access, Supervised);
    assert!(AutoAcceptEdits.more_than(access) && Auto.more_than(AutoAcceptEdits));
    assert!(!access.more_than(Supervised) && !Supervised.more_than(Auto));
}

#[test]
fn the_last_word_on_a_pause_comes_home_with_it() {
    let paused = |then| match then {
        Then::Home(h) => h.paused,
        other => panic!("{other:?}"),
    };
    let now = 12 * HOUR;
    let there = sent(Step::There);
    // Paused here while that computer is off, then brought back, whatever it says of itself.
    let told = there.told(true, now);
    assert_eq!(told.ask(), Ask::Pause(true, now));
    let Some(Then::Keep(back)) = told.home(now) else {
        panic!("it's asked back")
    };
    assert!(paused(back.heard(Ask::Back, said(false, 0), now)));
    assert!(paused(back.heard(Ask::Back, Answer::Missing, now)));
    // Or that computer refuses, or can't be asked any more.
    let Then::Keep(refused) = told.heard(told.ask(), Answer::Refused("no".into()), now) else {
        panic!("it says why")
    };
    assert_eq!(refused.pause, Some(true));
    let lost = Sent {
        step: Step::Lost,
        ..told
    };
    assert!(paused(lost.home(now).unwrap()));
    // Paused by the person there: it comes back so.
    let back = sent(Step::Returning);
    let held = Answer::Said(Said {
        paused: true,
        held: true,
        ..says(false, 0)
    });
    assert!(paused(back.heard(Ask::Back, held, now)));
    // Paused and resumed before the first was answered: the second still goes.
    let twice = there.told(true, now).told(false, now);
    assert_eq!(twice.ask(), Ask::Pause(false, now + 1));
}

#[test]
fn what_it_learned_there_comes_home_also_after_it_did() {
    let notes = || Some(vec!["tests are slow".to_string()]);
    let said = |notes| {
        Answer::Said(Said {
            notes,
            ..says(false, 0)
        })
    };
    let Then::Home(h) = sent(Step::Returning).heard(Ask::Back, said(notes()), 0) else {
        panic!("it's home")
    };
    assert_eq!(h.notes, notes());
    // Its last run is still going, and says nothing new; then it's over, and the bot learned more.
    let owed = sent(Step::Owed);
    assert_eq!(owed.heard(Ask::Done, said(None), 0), Then::Same);
    assert_eq!(
        owed.heard(Ask::Done, said(notes()), 0),
        Then::Since {
            runs: vec![],
            notes: notes()
        }
    );
    assert_eq!(owed.heard(Ask::Done, Answer::Forgotten, 0), Then::Forget);
}

// ---- both computers, cut off, stopped and started at any moment ----

/// Pseudo-random numbers, the same each time.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % sides
    }
}

/// The computer the bot is on: what's on its disk.
struct Laptop {
    row: Option<Sent>,
    /// The bot's own file: its last run, and whether the schedule is in it.
    last: i64,
    has: bool,
    paused: bool,
    notes: Vec<String>,
    moves: usize,
}

/// The other one: what's on its disk, and the moves it said it hasn't got, which it forgets when
/// Trek there stops.
struct Studio {
    row: Option<Taken>,
    paused: bool,
    /// What the bot learned there, a note a run, as each ends.
    notes: Vec<String>,
    /// A run is under way.
    running: bool,
    refused: Vec<String>,
}

impl Studio {
    /// As `workspace::schedules::there` answers.
    fn hear(&mut self, id: &str, ask: Ask, s: &Sent, clock: i64, dice: &mut Dice) -> Answer {
        let row = self.row.clone().filter(|r| r.id == id);
        let notes = Some(self.notes.clone())
            .filter(|n| !n.is_empty() && s.had.as_deref() != Some(&memory::digest(n)));
        let paused = self.paused;
        let says = |r: &Taken| {
            Answer::Said(Said {
                paused,
                held: r.held,
                notes: notes.clone().filter(|_| r.step == Stay::Over),
                ..says(r.step == Stay::Here, r.times.last)
            })
        };
        match (ask, row) {
            (Ask::Leave, _) => Answer::Leave([None, Some(true), Some(true)][dice.roll(3) as usize]),
            (Ask::Take, Some(r)) => says(&r),
            (Ask::Take, None) if self.refused.iter().any(|r| r == id) => {
                Answer::Refused("given up".into())
            }
            (Ask::Take, None) if self.row.is_some() || dice.roll(4) == 0 => {
                self.refused.push(id.into());
                Answer::Refused("no project".into())
            }
            (Ask::Take, None) => {
                let r = Taken {
                    id: id.into(),
                    bot: "guest".into(),
                    origin: s.bot.clone(),
                    from: "laptop".into(),
                    name: "Laptop".into(),
                    step: Stay::Here,
                    times: Times {
                        last: last_run(s.times.last, clock),
                        ..s.times.clone()
                    },
                    held: false,
                    paused: false,
                    word: 0,
                    notes: None,
                };
                self.row = Some(r.clone());
                self.paused = s.pause.unwrap_or(s.paused);
                (self.running, self.notes) = (false, vec![]);
                self.hear(id, Ask::State, s, clock, dice)
            }
            (Ask::Pause(on, at), Some(mut r)) => {
                if at > r.word {
                    self.paused = on || r.held;
                    r.word = at;
                    self.row = Some(r);
                }
                self.hear(id, Ask::State, s, clock, dice)
            }
            (Ask::State, Some(r)) => says(&r),
            (Ask::Back, Some(mut r)) => {
                r.step = Stay::Over;
                self.row = Some(r.clone());
                says(&r)
            }
            (Ask::Done, row) => {
                self.refused.push(id.into());
                if let Some(mut r) = row {
                    r.step = Stay::Over;
                    self.row = Some(r.clone());
                    if self.running || notes.is_some() {
                        return says(&r);
                    }
                    (self.row, self.notes) = (None, vec![]);
                }
                Answer::Forgotten
            }
            (Ask::Back, None) => {
                self.refused.push(id.into());
                Answer::Missing
            }
            (_, None) => Answer::Missing,
        }
    }
}

impl Laptop {
    /// As its person sees it.
    fn shows_paused(&self) -> bool {
        match self.row.as_ref().filter(|r| !r.step.runs_here()) {
            Some(r) => r.pause.unwrap_or(r.paused),
            None => self.paused,
        }
    }

    fn learn(&mut self, notes: Option<Vec<String>>) {
        let Some(notes) = notes else { return };
        if let Some(r) = &mut self.row {
            r.had = Some(memory::digest(&notes));
        }
        for n in notes {
            if !self.notes.contains(&n) {
                self.notes.push(n);
            }
        }
    }

    fn take_in(&mut self, then: Then, crash: bool) {
        let owed = |s: &Option<Sent>| {
            s.clone().map(|s| Sent {
                step: Step::Owed,
                pause: None,
                ..s
            })
        };
        match then {
            Then::Same => {}
            Then::Keep(mut s) => {
                let runs = s.step.runs_here();
                if self.row.as_ref().is_some_and(|r| r.step == Step::Asking) {
                    s.paused = self.paused;
                }
                self.row = Some(s);
                // Stopped before the bot's file is written: the row counts.
                if !crash {
                    self.has = runs;
                }
            }
            Then::Home(h) => {
                (self.has, self.last) = (true, h.last.max(self.last));
                self.paused = h.paused;
                let was = self.row.clone();
                self.learn(h.notes);
                self.row = match crash {
                    false => owed(&self.row),
                    true => was,
                };
            }
            Then::Since { notes, .. } => self.learn(notes),
            Then::Stayed(_) => self.row = owed(&self.row),
            Then::Forget => self.row = None,
        }
    }

    fn runs(&self) -> bool {
        self.has && self.row.as_ref().is_none_or(|r| r.step.runs_here())
    }
}

/// One life of the two, `steps` long. Every run is one that was due, whoever ran the last and
/// whatever its clock said.
fn live(seed: u64, steps: usize) {
    let mut dice = Dice(seed * 2654435761 + 1);
    let start = 1000 * HOUR;
    let mut times = sent(Step::There).times;
    // Every hour, or at a time of day, which clocks that differ reach one after the other.
    let daily = seed.is_multiple_of(2);
    if daily {
        times.schedule = Schedule::Day { hour: 9, minute: 0 };
    }
    // The studio's clock is this much ahead of the laptop's, or behind.
    let most = CLOCKS_APART as u64;
    let ahead = dice.roll(2 * most + 1) as i64 - CLOCKS_APART;
    let day = |clock: i64| (clock - 9 * HOUR).div_euclid(24 * HOUR);
    let mut a = Laptop {
        row: None,
        last: start,
        has: true,
        paused: false,
        notes: vec![],
        moves: 0,
    };
    let mut b = Studio {
        row: None,
        paused: false,
        notes: vec![],
        running: false,
        refused: vec![],
    };
    // Whether it's paused, by the last word of the person at the laptop. In some lives the one at
    // the studio has a say too: `hold`, theirs, which only they lift.
    let (mut paused, mut hold) = (false, false);
    let two = seed.is_multiple_of(3);
    // What the bot learned at the studio and nobody there threw away.
    let mut learned: Vec<String> = vec![];
    // Sent on a connection that has dropped since, and still to be heard there.
    let mut late: Vec<(Sent, Ask)> = vec![];
    let (mut now, mut newest, mut newest_day, mut ran) = (start, start, day(start), 0);
    let (mut a_on, mut b_on) = (true, true);
    for step in 0..steps + 200 {
        // At the end both stay on, and nobody touches anything.
        let calm = step >= steps;
        if calm {
            (a_on, b_on) = (true, true);
        }
        // Steps around 09:00 are short: that's where two clocks could each find it due.
        let close = daily && (now + HOUR).rem_euclid(24 * HOUR) / HOUR == 9;
        let long = match (daily, close) {
            (true, false) => 300,
            (true, true) => 8,
            _ => 40,
        };
        now += dice.roll(long) as i64 * 60 * 1000;
        let mut say = |a: &mut Laptop, on: bool| match a.row.clone().filter(|r| !r.step.runs_here())
        {
            // Only there can it be resumed, and the laptop's person is told so.
            Some(r) if r.held && !on => {}
            Some(r) => {
                a.row = Some(r.told(on, now));
                paused = on;
            }
            None => (a.paused, paused) = (on, on),
        };
        // The last thing anyone does is to resume it, in most lives.
        if step == steps && !seed.is_multiple_of(5) {
            if hold && let Some(r) = &mut b.row {
                (r.held, b.paused, hold) = (false, false, false);
            }
            say(&mut a, false);
        }
        if !calm {
            match dice.roll(15) {
                7 if a_on => say(&mut a, true),
                8 | 9 if a_on => say(&mut a, false),
                10 if b_on && two => {
                    if let Some(r) = b.row.as_mut().filter(|r| r.step == Stay::Here) {
                        hold = !hold;
                        (r.held, b.paused) = (hold, hold);
                    }
                }
                11 | 12 if b_on && b.running => {
                    b.running = false;
                    let note = format!("learned in run {ran}");
                    b.notes.push(note.clone());
                    learned.push(note);
                }
                0 => a_on = !a_on,
                1 => {
                    b_on = !b_on;
                    if !b_on {
                        // A run is cut off with Trek there.
                        b.running = false;
                        b.refused.clear();
                        late.clear();
                    }
                }
                2 | 3 if a_on && a.row.is_none() => {
                    a.moves += 1;
                    a.row = Some(Sent {
                        id: a.moves.to_string(),
                        times: Times {
                            last: a.last,
                            ..times.clone()
                        },
                        ..sent(Step::Asking)
                    });
                }
                4 if a_on => {
                    if let Some(then) = a.row.as_ref().and_then(|r| r.home(now)) {
                        a.take_in(then, false);
                    }
                }
                // Removed there by the person at it.
                5 if b_on => {
                    if let Some(r) = b.row.as_mut().filter(|_| dice.roll(5) == 0) {
                        r.step = Stay::Over;
                        b.running = false;
                        learned.retain(|n| !b.notes.contains(n));
                        b.notes.clear();
                    }
                }
                6 if b_on && !late.is_empty() => {
                    let (s, ask) = late.remove(0);
                    b.hear(&s.id, ask, &s, now + ahead, &mut dice);
                }
                _ => {}
            }
        }
        // The laptop asks; the request, the answer or the laptop itself may be lost.
        if a_on
            && b_on
            && let Some(mut s) = a.row.clone()
        {
            if s.step == Step::Asking {
                s.times.last = a.last;
                a.row = Some(s.clone());
            }
            let ask = s.ask();
            match if calm { 9 } else { dice.roll(10) } {
                0 => {}
                1 => late.push((s, ask)),
                n => {
                    let answer = b.hear(&s.id, ask, &s, now + ahead, &mut dice);
                    // 2: the answer is lost, or the laptop couldn't save what it makes of it.
                    if n != 2 {
                        a.take_in(s.heard(ask, answer, now), n == 3);
                    }
                }
            }
        }
        if calm {
            b.running = false;
        }
        // Nobody's word on a pause is lost on the way, there or back.
        assert!(
            two || a.shows_paused() == paused,
            "seed {seed}, step {step}: the pause is lost: {paused}, {:?}",
            a.row
        );
        hold &= (b.row.as_ref()).is_some_and(|r| r.step == Stay::Here);
        assert!(!hold || b.paused, "seed {seed}, step {step}: resumed there");
        // `clock`: what the one that runs it goes by.
        let mut run = |last: &mut i64, clock: i64| {
            let fresh = match daily {
                true => day(clock) > newest_day,
                false => now - newest >= HOUR - 2 * CLOCKS_APART,
            };
            assert!(fresh, "seed {seed}, step {step}: it ran twice");
            *last = clock.max(*last);
            (newest, newest_day, ran) = (now, day(clock), ran + 1);
        };
        let due = |last: i64, clock: i64| {
            Times {
                last,
                ..times.clone()
            }
            .due(clock)
        };
        if a_on && a.runs() && !a.paused && due(a.last, now) {
            run(&mut a.last, now);
        }
        if b_on
            && let Some(r) = b.row.as_mut()
            && r.step == Stay::Here
            && !b.paused
            && due(r.times.last, now + ahead)
        {
            run(&mut r.times.last, now + ahead);
            b.running = true;
        }
    }
    // It has one home at the end, and has run there, unless it was removed there.
    let lost = (a.row.as_ref()).is_some_and(|r| r.step == Step::Lost);
    let there = (b.row.as_ref()).is_some_and(|r| r.step == Stay::Here);
    assert_eq!(
        usize::from(a.runs()) + usize::from(there) + usize::from(lost),
        1,
        "seed {seed}: {:?} {:?}",
        a.row,
        b.row
    );
    let often = if daily {
        24 * HOUR + 6 * HOUR
    } else {
        2 * HOUR
    };
    let rests = match there {
        true => b.paused,
        false => a.paused,
    };
    assert!(two || lost || rests == paused, "seed {seed}: {paused}");
    assert!(
        rests || lost || now - newest < often,
        "seed {seed}: it stopped"
    );
    let kept = |n: &String| a.notes.contains(n) || b.notes.contains(n);
    assert!(learned.iter().all(kept), "seed {seed}: it forgot something");
}

#[test]
fn it_runs_once_wherever_either_computer_is_cut_off_or_stops() {
    for seed in 1..=3000 {
        live(seed, 120);
    }
}

#[test]
fn a_schedule_is_just_due_for_a_few_minutes_each_time_it_comes_round() {
    const MIN: i64 = 60 * 1000;
    let t = sent(Step::There).times;
    assert!(!t.just_due(11 * HOUR - MIN));
    assert!(t.just_due(11 * HOUR));
    assert!(t.just_due(11 * HOUR + 4 * MIN));
    assert!(!t.just_due(11 * HOUR + 5 * MIN));
    assert!(t.just_due(13 * HOUR + MIN), "and each hour after");
    // Each that comes due after that, though none ran.
    let day = Times {
        schedule: Schedule::Day { hour: 9, minute: 0 },
        last: 0,
        ..t
    };
    assert!(!day.just_due(at("2026-12-02T08:59:00Z")));
    assert!(day.just_due(at("2026-12-02T09:01:00Z")));
    assert!(!day.just_due(at("2026-12-02T10:00:00Z")));
    assert!(day.just_due(at("2026-12-03T09:01:00Z")));
}
