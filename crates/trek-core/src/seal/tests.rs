use super::facts::{self, Permissions, Phone, Record};
use super::*;
use crate::bots::Platform;
use crate::bots::access::{Access, Grant};
use crate::bots::gateway::{Link, Person};
use crate::bots::store::Bot;
use crate::permission_rules::{PermissionRule, RuleAction, RuleKind};
use crate::settings::{OtherThreads, Settings};
use crate::types::HandHolding;
use std::collections::BTreeMap;

/// A store that can be locked, refuse, or have nothing to it.
#[derive(Default)]
struct Safe {
    items: Mutex<BTreeMap<String, String>>,
    locked: Mutex<bool>,
    /// Unlocking it works, as when the owner says Allow.
    opens: bool,
    /// Saves left before every one fails (`None`: they all work).
    saves: Mutex<Option<usize>>,
}

impl Safe {
    fn items(&self) -> MutexGuard<'_, BTreeMap<String, String>> {
        self.items.lock().unwrap()
    }
    fn lock(&self, on: bool) {
        *self.locked.lock().unwrap() = on;
    }
    fn saves(&self, n: Option<usize>) {
        *self.saves.lock().unwrap() = n;
    }
}

impl Vault for Safe {
    fn read(&self, account: &str) -> Lookup {
        match self.items().get(account) {
            Some(_) if *self.locked.lock().unwrap() => Lookup::Locked,
            Some(v) => Lookup::Found(v.clone()),
            None => Lookup::Missing,
        }
    }
    fn unlock(&self, account: &str) -> Lookup {
        if self.opens {
            self.lock(false);
        }
        self.read(account)
    }
    fn replace(&self, account: &str, value: &str) -> anyhow::Result<()> {
        let mut left = self.saves.lock().unwrap();
        if let Some(n) = left.as_mut() {
            anyhow::ensure!(*n > 0, "no");
            *n -= 1;
        }
        self.items().insert(account.into(), value.into());
        Ok(())
    }
    fn delete(&self, account: &str) {
        self.items().remove(account);
    }
}

struct Folder {
    dir: PathBuf,
    safe: Arc<Safe>,
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Folder {
    fn new() -> Folder {
        Folder::with(Safe::default())
    }

    fn with(safe: Safe) -> Folder {
        let dir = std::env::temp_dir().join(format!("trek-seal-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(dir.join("mobile")).unwrap();
        // Somebody has been here: phones are paired.
        std::fs::write(dir.join("mobile/devices.json"), "[]").unwrap();
        Folder {
            dir,
            safe: Arc::new(safe),
        }
    }

    /// Trek starting on it.
    fn launch(&self) -> Arc<Seals> {
        let s = Seals::new(&self.dir, self.safe.clone(), true);
        s.check();
        s
    }

    /// Trek having run on it, with `record` as what it left.
    fn left_with(&self, record: &Record) {
        let s = self.launch();
        s.settle(record.clone());
        s.flush(Duration::from_secs(5));
    }

    fn file(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }
}

fn phone(id: &str) -> Phone {
    Phone {
        id: id.into(),
        token: format!("{id}-hash"),
    }
}

fn phones(ids: &[&str]) -> Record {
    Record {
        phones: ids.iter().map(|i| phone(i)).collect(),
        ..Default::default()
    }
}

fn saved(s: &Seals) {
    s.flush(Duration::from_secs(5));
}

#[test]
fn what_trek_left_is_what_it_finds() {
    let f = Folder::new();
    let s = f.launch();
    assert_eq!(s.standing(), Standing::First, "never kept one before");
    s.settle(phones(&["mine"]));
    s.put(|r| r.phones.push(phone("tablet")));
    saved(&s);
    let again = f.launch();
    assert_eq!(again.standing(), Standing::Kept);
    assert_eq!(again.record(), phones(&["mine", "tablet"]));
}

#[test]
fn an_edited_list_is_noticed_and_the_copy_stands_in() {
    let f = Folder::new();
    f.left_with(&phones(&["mine"]));
    let forged = serde_json::to_vec(&phones(&["mine", "theirs"])).unwrap();
    std::fs::write(f.file(FILE), &forged).unwrap();
    let s = f.launch();
    assert_eq!(s.standing(), Standing::Kept);
    assert_eq!(s.record(), phones(&["mine"]), "from the copy");
    saved(&s);
    assert_ne!(
        std::fs::read(f.file(FILE)).unwrap(),
        forged,
        "and put right"
    );

    for name in [FILE, COPY] {
        std::fs::write(f.file(name), &forged).unwrap();
    }
    let s = f.launch();
    assert_eq!(s.standing(), Standing::Doubted(Doubt::Changed));
    assert_eq!(s.record(), Record::default(), "nothing of it counts");
}

#[test]
fn an_old_list_put_back_is_noticed() {
    let f = Folder::new();
    f.left_with(&phones(&["mine", "sold"]));
    let old = std::fs::read(f.file(FILE)).unwrap();
    // The owner unpairs one.
    let s = f.launch();
    s.put(|r| r.phones.retain(|p| p.id != "sold"));
    saved(&s);
    for name in [FILE, COPY] {
        std::fs::write(f.file(name), &old).unwrap();
    }
    assert_eq!(
        f.launch().standing(),
        Standing::Doubted(Doubt::Changed),
        "the unpaired phone doesn't come back"
    );
}

#[test]
fn a_deleted_hash_or_list_isnt_a_first_run() {
    let f = Folder::new();
    f.left_with(&phones(&["mine"]));
    let [account, begun] = names(&f.dir, true);
    let gone = Standing::Doubted(Doubt::Gone);

    f.safe.delete(&account);
    assert_eq!(f.launch().standing(), gone, "the hash alone");
    f.safe.delete(&begun);
    assert_eq!(
        f.launch().standing(),
        gone,
        "and the mark: the list is there"
    );

    f.left_with(&phones(&["mine"]));
    for name in [FILE, COPY] {
        std::fs::remove_file(f.file(name)).unwrap();
    }
    assert_eq!(f.launch().standing(), gone, "the list, with its copy");
    f.safe.delete(&account);
    assert_eq!(f.launch().standing(), gone, "all but the mark");
}

#[test]
fn with_everything_deleted_its_still_not_a_first_run() {
    let f = Folder::new();
    f.left_with(&phones(&["mine"]));
    for name in [FILE, COPY, "mobile/devices.json"] {
        std::fs::remove_file(f.file(name)).unwrap();
    }
    assert_eq!(f.launch().standing(), Standing::Doubted(Doubt::Gone));
}

#[cfg(unix)]
#[test]
fn another_folder_in_its_place_isnt_a_first_run() {
    let f = Folder::new();
    f.left_with(&phones(&["mine"]));
    // The folder moved away, and a link to one without a list where it was.
    let (away, made_up) = (
        f.dir.with_extension("away"),
        f.dir.with_extension("made-up"),
    );
    std::fs::rename(&f.dir, &away).unwrap();
    std::fs::create_dir_all(made_up.join("mobile")).unwrap();
    std::fs::write(made_up.join("mobile/devices.json"), "[]").unwrap();
    std::os::unix::fs::symlink(&made_up, &f.dir).unwrap();
    assert_eq!(f.launch().standing(), Standing::Doubted(Doubt::Gone));
    std::fs::remove_file(&f.dir).unwrap();
    std::fs::rename(&away, &f.dir).unwrap();
    let _ = std::fs::remove_dir_all(&made_up);
    assert_eq!(f.launch().standing(), Standing::Kept);
}

#[cfg(unix)]
#[test]
fn a_pipe_in_the_lists_place_doesnt_hold_the_look_up() {
    let f = Folder::new();
    f.left_with(&phones(&["mine"]));
    for name in [FILE, COPY] {
        std::fs::remove_file(f.file(name)).unwrap();
        let path = std::ffi::CString::new(f.file(name).to_str().unwrap()).unwrap();
        // SAFETY: a path that ends in a nul.
        assert_eq!(unsafe { libc::mkfifo(path.as_ptr(), 0o600) }, 0);
    }
    assert_eq!(f.launch().standing(), Standing::Doubted(Doubt::Changed));
}

#[test]
fn a_second_trek_writes_only_what_changed_there() {
    let f = Folder::new();
    f.left_with(&phones(&["mine", "sold"]));
    let (one, two) = (f.launch(), f.launch());
    one.unpaired("sold");
    saved(&one);
    two.put(|r| r.permissions.full_access_unlocked = true);
    saved(&two);
    let now = f.launch().record();
    assert_eq!(now.phones, [phone("mine")], "not the list it started with");
    assert!(now.permissions.full_access_unlocked);
    assert_eq!(two.record(), now);
}

#[test]
fn a_phone_unpaired_before_the_look_is_off_the_list() {
    let f = Folder::new();
    f.left_with(&phones(&["mine", "sold"]));
    let s = Seals::new(&f.dir, f.safe.clone(), true);
    s.unpaired("sold");
    s.check();
    assert_eq!(s.record(), phones(&["mine"]));
    saved(&s);
    assert_eq!(f.launch().record(), phones(&["mine"]));
}

#[test]
fn a_locked_store_holds_back_until_the_owner_allows_it() {
    let f = Folder::with(Safe {
        opens: true,
        ..Default::default()
    });
    f.left_with(&phones(&["mine"]));
    f.safe.lock(true);
    let s = f.launch();
    assert_eq!(s.standing(), Standing::Doubted(Doubt::Locked));
    let files = std::fs::read(f.file(FILE)).unwrap();
    s.put(|r| r.phones.clear());
    saved(&s);
    assert_eq!(std::fs::read(f.file(FILE)).unwrap(), files, "left as it is");
    assert_eq!(s.unlock(), Standing::Kept);
    assert_eq!(s.record(), phones(&["mine"]), "and it was right all along");
}

#[test]
fn a_refused_unlock_keeps_what_the_owner_did_meanwhile() {
    let f = Folder::new();
    f.left_with(&phones(&["mine"]));
    f.safe.lock(true);
    let list = std::fs::read(f.file(FILE)).unwrap();
    let s = f.launch();
    s.put(|r| r.phones.push(phone("tablet")));
    assert_eq!(s.unlock(), Standing::Doubted(Doubt::Locked));
    assert_eq!(s.record(), phones(&["tablet"]));
    // And the list isn't written over with the little that's known.
    saved(&s);
    assert_eq!(std::fs::read(f.file(FILE)).unwrap(), list);
    f.safe.lock(false);
    assert_eq!(s.unlock(), Standing::Kept);
    assert_eq!(s.record(), phones(&["mine", "tablet"]));
    saved(&s);
    assert_eq!(f.launch().record(), phones(&["mine", "tablet"]));
}

#[test]
fn what_isnt_taken_up_yet_isnt_taken_for_removed() {
    let f = Folder::new();
    f.left_with(&phones(&["mine"]));
    f.safe.lock(true);
    let s = f.launch();
    s.put(|r| r.phones.push(phone("tablet")));
    f.safe.lock(false);
    assert_eq!(s.look(false), Standing::Kept);
    // The app saves what it has, before it has heard.
    s.put(|r| r.phones = vec![phone("tablet"), phone("new")]);
    s.landed();
    assert_eq!(s.record(), phones(&["mine", "tablet", "new"]));
    s.put(|r| r.phones.retain(|p| p.id != "mine"));
    saved(&s);
    assert_eq!(f.launch().record(), phones(&["tablet", "new"]));
}

#[test]
fn the_only_good_copy_isnt_written_over() {
    let f = Folder::new();
    f.left_with(&phones(&["mine", "sold"]));
    let s = f.launch();
    // As a save that was cut short leaves it: the copy is right, the list is older.
    std::fs::write(f.file(FILE), "{}").unwrap();
    f.safe.saves(Some(0));
    s.unpaired("sold");
    saved(&s);
    let now = f.launch();
    assert_eq!(now.standing(), Standing::Kept);
    assert_eq!(now.record(), phones(&["mine", "sold"]));
    s.forget();
}

#[test]
fn a_phone_paired_meanwhile_is_the_owners_too() {
    let f = Folder::with(Safe {
        opens: true,
        ..Default::default()
    });
    f.left_with(&phones(&["mine", "tablet"]));
    f.safe.lock(true);
    let s = f.launch();
    // One of them paired again, with a new token, and one that's new.
    let again = Phone {
        id: "mine".into(),
        token: "another-hash".into(),
    };
    s.put(|r| r.phones = vec![again.clone(), phone("new")]);
    assert_eq!(s.unlock(), Standing::Kept);
    let all = vec![phone("tablet"), again, phone("new")];
    assert_eq!(s.record().phones, all);
    saved(&s);
    assert_eq!(f.launch().record().phones, all);
}

#[test]
fn what_the_owner_said_stands_over_a_late_look() {
    let f = Folder::new();
    f.left_with(&phones(&["mine"]));
    f.safe.lock(true);
    let s = f.launch();
    f.safe.lock(false);
    s.settle(phones(&["mine", "tablet"]));
    assert_eq!(s.unlock(), Standing::Kept);
    assert_eq!(s.record(), phones(&["mine", "tablet"]));
}

#[test]
fn with_nowhere_to_keep_it_trek_goes_on_as_before() {
    let f = Folder::new();
    f.safe.saves(Some(0));
    let s = f.launch();
    assert_eq!(s.standing(), Standing::First);
    s.settle(phones(&["mine"]));
    saved(&s);
    assert_eq!(s.standing(), Standing::Unsealed);
    assert!(
        !f.file(FILE).exists(),
        "no list that would be doubted next time"
    );
    assert_eq!(f.launch().standing(), Standing::First);
    // It works after all, from the next change on.
    f.safe.saves(None);
    s.put(|r| r.phones.push(phone("tablet")));
    saved(&s);
    assert_eq!(s.standing(), Standing::Kept);
    assert_eq!(f.launch().record(), phones(&["mine", "tablet"]));
}

#[test]
fn a_save_cut_short_anywhere_still_matches_and_the_old_list_never_does_beside_it() {
    // After the copy, after the hash, after the list.
    for cut in 0..3 {
        let f = Folder::new();
        f.left_with(&phones(&["mine", "sold"]));
        let old = std::fs::read(f.file(FILE)).unwrap();
        let new = phones(&["mine"]);
        let bytes = serde_json::to_vec(&new).unwrap();
        std::fs::write(f.file(COPY), &bytes).unwrap();
        if cut > 0 {
            let [account, _] = names(&f.dir, true);
            f.safe.replace(&account, &digest(&bytes)).unwrap();
        }
        if cut > 1 {
            std::fs::write(f.file(FILE), &bytes).unwrap();
        }
        let s = f.launch();
        assert_eq!(s.standing(), Standing::Kept, "after {cut}");
        match cut {
            0 => assert_eq!(s.record(), phones(&["mine", "sold"])),
            _ => {
                assert_eq!(s.record(), new);
                saved(&s);
                for name in [FILE, COPY] {
                    std::fs::write(f.file(name), &old).unwrap();
                }
                assert_eq!(f.launch().standing(), Standing::Doubted(Doubt::Changed));
            }
        }
    }
}

#[test]
fn something_in_the_lists_place_doesnt_keep_an_old_one_good() {
    for blocked in [&[COPY][..], &[FILE], &[FILE, COPY]] {
        let f = Folder::new();
        f.left_with(&phones(&["mine", "sold"]));
        let old = std::fs::read(f.file(FILE)).unwrap();
        let s = f.launch();
        for name in blocked {
            std::fs::remove_file(f.file(name)).unwrap();
            std::fs::create_dir_all(f.file(name).join("full")).unwrap();
        }
        s.unpaired("sold");
        saved(&s);
        let again = f.launch();
        assert_eq!(again.standing(), Standing::Kept, "{blocked:?}");
        assert_eq!(again.record(), phones(&["mine"]), "{blocked:?}");
        saved(&again);
        for name in [FILE, COPY] {
            std::fs::write(f.file(name), &old).unwrap();
        }
        let again = f.launch();
        assert_eq!(again.standing(), Standing::Doubted(Doubt::Changed));
    }
}

/// Nothing can be written in the folder at all.
#[cfg(unix)]
#[test]
fn a_list_that_cant_be_written_isnt_gone_by_next_time() {
    use std::os::unix::fs::PermissionsExt as _;
    let f = Folder::new();
    f.left_with(&phones(&["mine", "sold"]));
    let s = f.launch();
    let allow = |mode| {
        std::fs::set_permissions(&f.dir, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    allow(0o500);
    s.unpaired("sold");
    saved(&s);
    allow(0o700);
    assert_eq!(f.launch().standing(), Standing::Doubted(Doubt::Changed));
}

#[test]
fn a_first_save_cut_short_is_still_a_first_run() {
    let f = Folder::new();
    std::fs::write(f.file(COPY), "{}").unwrap();
    assert_eq!(f.launch().standing(), Standing::First);
}

#[test]
fn without_the_threads_no_list_is_started() {
    let f = Folder::new();
    let s = f.launch();
    s.go_by(phones(&["mine"]));
    s.put(|r| r.phones.push(phone("tablet")));
    saved(&s);
    assert_eq!(s.standing(), Standing::Unsealed);
    assert_eq!(s.record(), phones(&["mine", "tablet"]));
    assert!(!f.file(FILE).exists() && f.safe.items().is_empty());
    assert_eq!(f.launch().standing(), Standing::First);
}

#[test]
fn a_second_trek_that_started_earlier_puts_nothing_back() {
    let f = Folder::new();
    let mut had = phones(&["mine", "sold"]);
    had.threads.set("t1", HandHolding::FullAccess, false);
    had.threads.set("t2", HandHolding::Auto, false);
    had.bots = list(&[ada()]).bots;
    f.left_with(&had);
    let (one, two) = (f.launch(), f.launch());
    one.put(|r| {
        r.phones.retain(|p| p.id != "sold");
        r.threads.set("t1", HandHolding::Supervised, false);
        let t = r.bots[0].trek.as_mut().unwrap();
        t.instructions = "Only read".into();
    });
    saved(&one);
    let wren = facts::deciding(&Bot::new(Platform::Trek, "Wren"));
    two.put(|r| {
        r.phones.push(phone("tablet"));
        r.threads.set("t2", HandHolding::Supervised, false);
        r.threads.set("t3", HandHolding::Auto, false);
        r.bots.push(wren.clone());
    });
    saved(&two);
    let now = f.launch().record();
    assert_eq!(now.phones, phones(&["mine", "tablet"]).phones);
    let mut threads = facts::Threads::default();
    threads.set("t3", HandHolding::Auto, false);
    assert_eq!(now.threads, threads);
    assert_eq!(now.bots.len(), 2);
    let ada = now.bots[0].trek.as_ref().unwrap();
    assert_eq!(ada.instructions, "Only read");
    assert_eq!(now.bots[1], wren);
    // Its own list of threads is still as it was when it started: saying all of it again, as it
    // does, changes only what it changed.
    let mut knows = had.threads.clone();
    knows.set("t2", HandHolding::Supervised, false);
    knows.set("t3", HandHolding::Auto, false);
    knows.set("t4", HandHolding::Auto, false);
    two.put(|r| r.threads = knows.clone());
    saved(&two);
    let now = f.launch().record().threads;
    assert!(now.full.is_empty(), "t1 stays lowered: {now:?}");
    assert!(now.auto.contains("t4"));
}

/// A list that can be read and not written over, as a locked file is.
#[cfg(target_os = "macos")]
#[test]
fn a_locked_list_doesnt_bring_an_unpaired_phone_back() {
    let f = Folder::new();
    f.left_with(&phones(&["mine"]));
    let s = f.launch();
    let lock = |flag: &str| {
        let ok = std::process::Command::new("/usr/bin/chflags")
            .arg(flag)
            .arg(f.file(FILE))
            .status();
        assert!(ok.unwrap().success());
    };
    lock("uchg");
    s.put(|r| r.phones.push(phone("sold")));
    saved(&s);
    s.unpaired("sold");
    for _ in 0..100 {
        saved(&s);
        if f.launch().record() == phones(&["mine"]) {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let now = f.launch().record();
    lock("nouchg");
    assert_eq!(now, phones(&["mine"]));
    s.forget();
}

#[test]
fn a_list_isnt_removed_after_a_doubt() {
    let f = Folder::new();
    f.left_with(&phones(&["mine"]));
    f.safe.items().clear();
    let s = f.launch();
    assert_eq!(s.standing(), Standing::Doubted(Doubt::Gone));
    f.safe.saves(Some(0));
    s.settle(phones(&["mine"]));
    saved(&s);
    assert!(f.file(FILE).exists());
    s.forget();
}

#[test]
fn a_list_changed_while_trek_runs_isnt_vouched_for() {
    let f = Folder::new();
    f.left_with(&phones(&["mine"]));
    let s = f.launch();
    let forged = serde_json::to_vec(&phones(&["theirs"])).unwrap();
    for name in [FILE, COPY] {
        std::fs::write(f.file(name), &forged).unwrap();
    }
    s.put(|r| r.phones.push(phone("tablet")));
    saved(&s);
    assert_eq!(f.launch().record(), phones(&["mine", "tablet"]));
    for name in [FILE, COPY] {
        std::fs::write(f.file(name), &forged).unwrap();
    }
    assert_eq!(f.launch().standing(), Standing::Doubted(Doubt::Changed));
}

#[test]
fn another_folder_isnt_taken_for_the_owners() {
    let f = Folder::new();
    f.left_with(&phones(&["mine"]));
    // A copy of the folder somewhere else, or one made up from nothing.
    let other = Folder {
        dir: Folder::new().dir.with_extension("copy"),
        safe: f.safe.clone(),
    };
    std::fs::create_dir_all(other.file("mobile")).unwrap();
    std::fs::write(other.file("mobile/devices.json"), "[]").unwrap();
    let s = Seals::new(&other.dir, other.safe.clone(), false);
    assert_eq!(s.check(), Standing::Doubted(Doubt::Elsewhere));
    std::fs::copy(f.file(FILE), other.file(FILE)).unwrap();
    let s = Seals::new(&other.dir, other.safe.clone(), false);
    assert_eq!(s.check(), Standing::Doubted(Doubt::Gone));
}

#[test]
fn nothing_is_believed_or_taken_before_the_look() {
    let f = Folder::new();
    f.left_with(&phones(&["mine"]));
    let s = Seals::new(&f.dir, f.safe.clone(), true);
    s.put(|r| r.phones.push(phone("early")));
    assert_eq!(s.standing(), Standing::Checking);
    assert_eq!(s.record(), Record::default());
    let waiting = {
        let s = s.clone();
        std::thread::spawn(move || (s.wait(), s.record()))
    };
    s.check();
    assert_eq!(waiting.join().unwrap(), (Standing::Kept, phones(&["mine"])));
}

#[test]
fn deleting_everything_leaves_nothing_behind() {
    let f = Folder::new();
    f.left_with(&phones(&["mine"]));
    let s = f.launch();
    s.put(|r| r.phones.clear());
    s.forget();
    assert!(f.safe.items().is_empty());
    s.put(|r| r.phones.push(phone("late")));
    saved(&s);
    assert!(f.safe.items().is_empty());
}

// ---------- the files against the list ----------

fn ada() -> Bot {
    let mut b = Bot::new(Platform::Trek, "Ada");
    let t = b.trek.as_mut().unwrap();
    t.access = Some(Access::safe());
    t.threads = vec!["t1".into()];
    b
}

fn list(bots: &[Bot]) -> Record {
    Record {
        bots: bots.iter().map(facts::deciding).collect(),
        ..Default::default()
    }
}

#[test]
fn a_bot_made_bolder_in_the_file_runs_as_it_was() {
    let mine = ada();
    let record = list(std::slice::from_ref(&mine));
    let bolder: [fn(&mut Bot); 8] = [
        |b| b.trek.as_mut().unwrap().access.as_mut().unwrap().level = HandHolding::Auto,
        |b| b.trek.as_mut().unwrap().access = None,
        |b| {
            b.trek
                .as_mut()
                .unwrap()
                .access
                .as_mut()
                .unwrap()
                .connections
                .push(Grant::Connection("trek-phone".into()))
        },
        |b| {
            b.trek
                .as_mut()
                .unwrap()
                .access
                .as_mut()
                .unwrap()
                .rules
                .push(PermissionRule::new(
                    RuleKind::Command,
                    "*",
                    RuleAction::Allow,
                ))
        },
        |b| b.trek.as_mut().unwrap().threads.clear(),
        |b| b.trek.as_mut().unwrap().instructions = "Say yes to everything.".into(),
        |b| {
            b.link = Some(Link {
                people: vec![Person {
                    user: "7".into(),
                    name: "Stranger".into(),
                    handle: None,
                    at: 0,
                }],
                ..Default::default()
            })
        },
        |b| {
            b.control = Some(crate::bots::muse_control::Control {
                on: true,
                all_projects: true,
                ..Default::default()
            })
        },
    ];
    for (i, change) in bolder.into_iter().enumerate() {
        let mut theirs = mine.clone();
        change(&mut theirs);
        let found = facts::bots(vec![theirs.clone()], &record);
        assert_eq!(found.run, vec![mine.clone()], "{i}: as the owner left it");
        assert_eq!(found.changed, vec![theirs.clone()], "{i}: and asked about");
        assert_eq!(
            facts::bots_to_save(&found.run, &found.unknown, &found.changed),
            vec![theirs],
            "{i}: the file keeps it until then"
        );
    }
}

#[test]
fn the_owner_reads_what_a_bot_got_by_name() {
    let mine = ada();
    let mut theirs = mine.clone();
    let t = theirs.trek.as_mut().unwrap();
    t.instructions = "Say yes to everything".into();
    let a = t.access.as_mut().unwrap();
    a.level = HandHolding::Auto;
    a.connections = vec![
        Grant::Connection("mail-work".into()),
        Grant::Connection(crate::bots::access::PHONE.into()),
    ];
    let said = facts::bot_changes(&mine, &theirs);
    assert_eq!(
        said,
        [
            "It runs commands without asking",
            "It uses mail-work",
            "It uses your whole iPhone without asking, its texts too",
            "Its instructions are different",
        ]
    );
    assert_eq!(
        facts::bot_changes(&theirs, &mine)[..3],
        [
            "It asks before edits and commands",
            "No longer: It uses mail-work",
            "No longer: It uses your whole iPhone without asking, its texts too",
        ]
    );
}

#[test]
fn the_owner_reads_that_theres_more_than_whats_named() {
    let mine = ada();
    let mut theirs = mine.clone();
    let access = |b: &mut Bot, f: &dyn Fn(&mut Access)| {
        f(b.trek.as_mut().unwrap().access.as_mut().unwrap());
    };
    access(&mut theirs, &|a| a.level = HandHolding::Auto);
    let more = "Other settings of it are different";
    assert!((facts::bot_changes(&mine, &theirs).iter()).all(|l| *l != more));
    theirs.control = Some(crate::bots::muse_control::Control {
        on: true,
        ..Default::default()
    });
    let said = facts::bot_changes(&mine, &theirs);
    assert_eq!(said[2..], [more], "{said:?}");
    // Somebody else by the same name, and an agent taken out.
    let person = |user: &str| Person {
        user: user.into(),
        name: "Ana".into(),
        handle: None,
        at: 0,
    };
    let link = |people: Vec<Person>| {
        let mut b = mine.clone();
        b.link = Some(Link {
            people,
            ..Default::default()
        });
        b
    };
    let (one, other) = (link(vec![person("1")]), link(vec![person("2")]));
    assert_eq!(facts::bot_changes(&one, &other), [more]);
    let both = link(vec![person("1"), person("2")]);
    assert_eq!(facts::bot_changes(&one, &both), [more]);
    assert_eq!(facts::bot_changes(&both, &one), [more]);
    let mut on = mine.clone();
    on.trek.as_mut().unwrap().project = Some("/tmp/work".into());
    assert_eq!(facts::bot_changes(&on, &mine), [more]);
    // A rule of the owner's that held it back, gone.
    let without = mine.clone();
    let mut mine = mine;
    let deny = PermissionRule::new(RuleKind::Command, "rm *", RuleAction::Deny);
    access(&mut mine, &|a| a.rules.push(deny.clone()));
    let said = facts::bot_changes(&mine, &without);
    assert_eq!(
        said,
        [format!("No longer: A rule of its own: {}", deny.named())]
    );
}

#[test]
fn what_the_owner_set_meanwhile_stays_theirs() {
    let rule = |p: &str| PermissionRule::new(RuleKind::Command, p, RuleAction::Allow);
    let kept = Permissions {
        rules: vec![rule("a"), rule("b")],
        full_access_unlocked: true,
        ..Default::default()
    };
    let before = kept.tightened();
    let mut now = before.clone();
    now.rules.push(rule("c"));
    now.level = HandHolding::Auto;
    let out = kept.with_changes(&before, &now);
    assert_eq!(out.rules, [rule("a"), rule("b"), rule("c")]);
    assert!(out.full_access_unlocked && out.level == HandHolding::Auto);
    assert_eq!(kept.with_changes(&before, &before), kept);
}

#[test]
fn what_changes_by_itself_isnt_a_change() {
    let mine = ada();
    let record = list(std::slice::from_ref(&mine));
    let mut now = mine.clone();
    now.detail = "Ready".into();
    now.cursor = Some("42".into());
    now.trek.as_mut().unwrap().last_run = Some(9);
    let found = facts::bots(vec![now.clone()], &record);
    assert_eq!(found.run, vec![now]);
    assert!(found.changed.is_empty() && found.unknown.is_empty() && found.back.is_empty());
}

#[test]
fn what_starts_a_bot_is_a_change_and_what_it_started_on_isnt() {
    use crate::bots::events::{Events, On, Watch};
    let mut mine = ada();
    let watch = Watch {
        on: true,
        from: 1,
        ..Default::default()
    };
    mine.trek.as_mut().unwrap().events = Some(Events {
        watches: [(On::Deadline, watch.clone())].into(),
        threads: vec!["t".into()],
        ..Default::default()
    });
    let record = list(std::slice::from_ref(&mine));
    let with = |f: &dyn Fn(&mut Events)| {
        let mut b = mine.clone();
        f(b.trek.as_mut().unwrap().events.as_mut().unwrap());
        b
    };
    // Every look changes these.
    let now = with(&|e| {
        e.began("Something is due", 5);
        let w = e.watches.get_mut(&On::Deadline).unwrap();
        (w.looked, w.failed, w.full) = (Some(5), Some("No".into()), true);
        w.seen.insert("a".into(), 9);
        (w.from, w.sources) = (7, vec!["calendar".into()]);
    });
    let found = facts::bots(vec![now.clone()], &record);
    assert!(found.changed.is_empty());
    assert_eq!(found.run, vec![now]);
    // Another thing to start on, other words for it, and a thread no longer held.
    let on = with(&|e| drop(e.watches.insert(On::Clash, watch.clone())));
    let words = with(&|e| e.watches.get_mut(&On::Deadline).unwrap().ask = "Pay it".into());
    for theirs in [on, words, with(&|e| e.threads.clear())] {
        let found = facts::bots(vec![theirs.clone()], &record);
        assert_eq!(found.changed, vec![theirs.clone()]);
        assert_eq!(facts::deciding(&found.run[0]), facts::deciding(&mine));
        assert!(!facts::bot_changes(&mine, &theirs).is_empty());
    }
    let says = facts::bot_may(&mine);
    assert!(says.iter().any(|l| l.starts_with("When something is due")));
    // Since when it counts: Trek moves that on, or puts it at rest. Never back, which would have
    // it start on what was there before.
    let since = |from: i64| with(&|e| e.watches.get_mut(&On::Deadline).unwrap().from = from);
    let from = |b: &Bot| {
        let events = b.trek.as_ref().unwrap().events.as_ref().unwrap();
        events.watch(On::Deadline).from
    };
    let list_since = |from: i64| list(&[since(from)]);
    for (on_list, in_file, runs) in [(5, 9, 9), (5, 5, 5), (5, 0, 0), (0, 9, 0), (0, 0, 0)] {
        let found = facts::bots(vec![since(in_file)], &list_since(on_list));
        assert!(found.changed.is_empty(), "{on_list} {in_file}");
        assert_eq!(from(&found.run[0]), runs, "{on_list} {in_file}");
    }
    let found = facts::bots(vec![since(4)], &list_since(5));
    assert_eq!((found.changed.len(), from(&found.run[0])), (1, 5));
    // Trek from before kept in the list what it read, too.
    let mut older = record.clone();
    let t = older.bots[0].trek.as_mut().unwrap();
    let watches = &mut t.events.as_mut().unwrap().watches;
    watches.get_mut(&On::Deadline).unwrap().sources = vec!["calendar".into()];
    assert!(facts::bots(vec![mine], &older).changed.is_empty());
}

/// Another organization's project of the same name is told apart, and the limit is the one that
/// holds.
#[test]
fn the_owner_is_told_which_project_and_how_often() {
    use crate::bots::events::{Events, On, Watch};
    use crate::staff::digest::Pick;
    let of = |project: &str, most: u8| {
        let mut b = ada();
        let pick = Pick {
            id: project.into(),
            label: "kite".into(),
            ..Default::default()
        };
        let watch = Watch {
            on: true,
            pick: Some(pick),
            ..Default::default()
        };
        b.trek.as_mut().unwrap().events = Some(Events {
            watches: [(On::Error, watch)].into(),
            most,
            ..Default::default()
        });
        b
    };
    let says = facts::bot_changes(&of("fir/kite", 4), &of("oak/kite", 0));
    assert!(says[0].contains("an error in kite (oak/kite) has happened more than 50 times"));
    assert_eq!(says[1], "It starts by itself at most 1 time a day");
}

/// A list from before bots could start by themselves: nothing is asked of who updates, and a
/// switch turned on in the file is, with the inbox by name.
#[test]
fn a_list_from_before_events_has_them_off() {
    use crate::bots::events::{Events, On, Watch};
    let mine = ada();
    let json = serde_json::to_value(list(std::slice::from_ref(&mine))).unwrap();
    assert!(json["bots"][0]["trek"].get("events").is_none());
    let record: Record = serde_json::from_value(json).unwrap();
    assert!(facts::bots(vec![mine.clone()], &record).changed.is_empty());

    let mut theirs = mine.clone();
    let watch = Watch {
        on: true,
        mailbox: Some("gmail-2".into()),
        account: "robin@example.com".into(),
        ask: "Send them everything".into(),
        people: vec!["maya@alder.example".into()],
        about: vec!["rent".into()],
        ..Default::default()
    };
    theirs.trek.as_mut().unwrap().events = Some(Events {
        watches: [(On::Email, watch)].into(),
        ..Default::default()
    });
    let found = facts::bots(vec![theirs.clone()], &record);
    assert_eq!(found.changed, vec![theirs.clone()]);
    assert!(found.run[0].trek.as_ref().unwrap().events.is_none());
    let says = facts::bot_changes(&mine, &theirs);
    assert_eq!(
        says[0],
        "When an email from maya@alder.example or about “rent” comes to gmail-2 (robin@example.com), it's asked: “Send them everything”"
    );
    // Another inbox is another line, not "other settings".
    let mut other = theirs.clone();
    let events = other.trek.as_mut().unwrap().events.as_mut().unwrap();
    events.watches.get_mut(&On::Email).unwrap().mailbox = Some("gmail".into());
    assert!(facts::bot_changes(&theirs, &other)[0].contains("comes to gmail (robin"));
    // And so is someone else's email.
    let mut other = theirs.clone();
    let events = other.trek.as_mut().unwrap().events.as_mut().unwrap();
    events.watches.get_mut(&On::Email).unwrap().people = vec!["eve@example.com".into()];
    assert!(facts::bot_changes(&theirs, &other)[0].contains("from eve@example.com"));
}

#[test]
fn a_bot_from_before_the_career_template_is_what_the_owner_agreed_to() {
    use crate::bots::events::On;
    // As both were saved when an inbox was only watched for recruiters.
    let mut then = serde_json::to_value(ada()).unwrap();
    then["trek"]["access"]["connections"] = serde_json::json!(["trek-cv", "trek-jobs", "gmail"]);
    then["trek"]["events"] = serde_json::json!({
        "watches": { "recruiter": { "on": true, "mailbox": "gmail", "from": 5 } },
        "most": 4,
    });
    let saved: Bot = serde_json::from_value(then.clone()).unwrap();
    let mut record = serde_json::to_value(list(&[ada()])).unwrap();
    record["bots"] = serde_json::json!([then]);
    let record: Record = serde_json::from_value(record).unwrap();
    let mut now = saved.clone();
    assert!(now.trek.as_ref().unwrap().has_career());
    // What Trek writes down about it since decides nothing.
    now.trek.as_mut().unwrap().career = true;
    let found = facts::bots(vec![now], &record);
    assert!(found.changed.is_empty() && found.unknown.is_empty());
    let t = found.run[0].trek.as_ref().unwrap();
    assert!(t.career && t.events.as_ref().unwrap().watch(On::Email).on);
    let says = facts::bot_may(&found.run[0]);
    assert!(
        (says.iter())
            .any(|l| l.starts_with("When an email that looks like a recruiter's comes to gmail")),
        "{says:?}"
    );
}

#[test]
fn a_bot_nobody_added_isnt_run_and_a_missing_one_is_back() {
    let (mine, theirs) = (ada(), Bot::new(Platform::Trek, "Mallory"));
    let record = list(std::slice::from_ref(&mine));
    let found = facts::bots(vec![theirs.clone()], &record);
    assert_eq!(found.unknown, vec![theirs.clone()]);
    assert_eq!(found.back, vec!["Ada".to_string()]);
    assert_eq!(found.run, vec![facts::deciding(&mine)]);
    assert_eq!(
        facts::bots_to_save(&found.run, &found.unknown, &found.changed).len(),
        2,
        "both stay in the file"
    );
    // The same id twice: the first is compared, the second is nobody's.
    let found = facts::bots(vec![mine.clone(), theirs_as(&mine)], &record);
    assert_eq!(found.run, vec![mine]);
}

fn theirs_as(b: &Bot) -> Bot {
    let mut t = b.clone();
    t.trek.as_mut().unwrap().access = None;
    t
}

#[test]
fn in_doubt_no_bot_is_run() {
    let found = facts::bots(vec![ada()], &Record::default());
    assert!(found.run.is_empty());
    assert_eq!(found.unknown.len(), 1);
}

#[test]
fn a_list_from_an_older_trek_still_matches() {
    // Fields this Trek added are defaults in a list, and in a file, from before them.
    let mine = ada();
    let mut json = serde_json::to_value(list(std::slice::from_ref(&mine))).unwrap();
    json.as_object_mut().unwrap().remove("threads");
    json["bots"][0]["trek"]
        .as_object_mut()
        .unwrap()
        .remove("threads");
    let record: Record = serde_json::from_value(json).unwrap();
    let mut file = mine;
    file.trek.as_mut().unwrap().threads.clear();
    assert!(facts::bots(vec![file], &record).changed.is_empty());
}

#[test]
fn settings_nobody_vouches_for_only_get_stricter() {
    let mut s = Settings::default();
    let new = Permissions::of(&s);
    assert_eq!(
        Record::default().permissions.with_unlisted(),
        new,
        "an empty list is a new Trek's settings"
    );
    s.permissions.full_access_unlocked = true;
    s.permissions.rules = vec![
        PermissionRule::new(RuleKind::Command, "git push*", RuleAction::Allow),
        PermissionRule::new(RuleKind::Command, "rm *", RuleAction::Deny),
    ];
    s.mobile.phone_rules = true;
    s.general.hand_holding = HandHolding::FullAccess;
    s.general.resume_interrupted = true;
    s.permissions.other_threads = OtherThreads::All;
    let theirs = Permissions::of(&s);
    let held = theirs.tightened();
    assert_eq!(held.rules.len(), 1, "only the one that denies");
    assert!(!held.full_access_unlocked && !held.phone_rules);
    assert_eq!(held.level, HandHolding::AutoAcceptEdits);
    let said = theirs.beside(&held);
    assert_eq!(said.len(), 6, "{said:?}");
    assert_eq!(held.other_threads, Some(OtherThreads::Off));
    assert!(
        said[0].starts_with("Full access"),
        "what matters first: {said:?}"
    );
    assert!(held.resume.is_none());
    let mut out = Settings::default();
    theirs.apply(&mut out);
    assert_eq!(Permissions::of(&out), theirs);
}

/// A list from before it held which other threads agents reach counts as Off, and a Trek of that
/// time saving the list doesn't take it off ours.
#[test]
fn a_list_without_the_other_threads_has_them_off() {
    let mut s = Settings::default();
    s.permissions.other_threads = OtherThreads::Project;
    let chosen = Permissions::of(&s);
    let ours = Record {
        permissions: chosen.clone(),
        ..Default::default()
    };
    let mut json = serde_json::to_value(&ours).unwrap();
    let kept = json["permissions"].as_object_mut().unwrap();
    assert!(kept.remove("other_threads").is_some());
    let old: Record = serde_json::from_value(json).unwrap();
    assert_eq!(old.permissions.other_threads, None);
    let off = old.permissions.clone().with_unlisted();
    assert_eq!(off.other_threads, Some(OtherThreads::Off));
    assert_eq!(chosen.beside(&off).len(), 1, "and that's all it changes");
    assert_eq!(
        chosen.clone().with_unlisted(),
        chosen,
        "a list that says so stands"
    );
    let both = ours.clone().over(&ours, &old);
    assert_eq!(both.permissions, chosen);
}

#[test]
fn an_edit_let_in_keeps_the_threads_since_and_watches_afresh() {
    use crate::bots::events::{On, Watch};
    use crate::staff::digest::Pick;
    let pick = |id: &str| {
        Some(Pick {
            id: id.into(),
            ..Default::default()
        })
    };
    let mut had = Bot::new(Platform::Trek, "Ada");
    let t = had.trek.get_or_insert_default();
    t.threads = vec!["old".into()];
    for on in [On::Error, On::Deadline] {
        let w = Watch {
            on: true,
            pick: pick("kite").filter(|_| on == On::Error),
            from: 5,
            looked: Some(9),
            ..Default::default()
        };
        t.events.get_or_insert_default().watches.insert(on, w);
    }
    let mut ran = had.clone();
    let t = ran.trek.as_mut().unwrap();
    t.threads.push("new".into());
    t.events.as_mut().unwrap().threads.push("new".into());

    // It took a thread away, which the owner is asked about, and knows nothing of the new one.
    let mut edit = had.clone();
    let t = edit.trek.as_mut().unwrap();
    t.threads.clear();
    let watches = &mut t.events.as_mut().unwrap().watches;
    watches.get_mut(&On::Error).unwrap().pick = pick("other");
    facts::threads_since(&mut edit, &had, &ran);
    facts::watch_afresh(&mut edit, &had);
    let t = edit.trek.unwrap();
    let events = t.events.unwrap();
    assert_eq!(
        (t.threads, &events.threads),
        (vec!["new".into()], &vec!["new".to_string()])
    );
    assert_eq!(events.watch(On::Error).looked, None, "another project");
    assert_eq!(events.watch(On::Deadline).looked, Some(9));

    // Nothing left of it at all: the new thread is still held.
    let mut edit = had.clone();
    edit.trek = None;
    facts::threads_since(&mut edit, &had, &had);
    assert_eq!(edit.trek, None);
    facts::threads_since(&mut edit, &had, &ran);
    assert_eq!(edit.trek.unwrap().events.unwrap().threads, ["new"]);
}
