//! Phone notifications through the user's own iCloud (CloudKit), with no server of Trek's.
//!
//! The Mac writes one small record per note into a zone of the user's **private** database in
//! Trek's container (`iCloud.dev.trek.Trek`). Trek on iPhone, signed in to the same Apple
//! Account, keeps a query subscription on that zone, so Apple's push service shows the note
//! (`ios/TrekCloud/CloudNotes.swift` says how it's worded). What Apple can read of a record is
//! only what kind of news it is, in the words a note has with names off (`summary`), and which
//! thread it's about by id; the thread's title and project go in CloudKit's encrypted fields
//! (`heading`, `body`), whose keys live in the user's iCloud Keychain, and only when names are on.
//! The phone's notification extension decrypts them, shows them, and writes an ack record.
//!
//! The Mac counts those acks (`Ledger`): ntfy, when it has a topic, gets every note too until
//! iCloud has delivered [`PROVEN_AFTER`] in a row, and after that only the ones iCloud couldn't
//! take. A note iCloud took that no phone acknowledges within [`ACK_WITHIN`] starts the count
//! again. A Mac and a phone on different Apple Accounts never acknowledge anything, so ntfy keeps
//! carrying every note for them.
//!
//! It needs a build signed with Trek's Developer ID and provisioning profile (the iCloud
//! entitlement, `script/lib/sign.sh`). Any other build, or a Mac signed out of iCloud, stays on
//! the other routes without a word: [`status`] says which.

use serde::{Deserialize, Serialize};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Duration;

/// The container is Trek's, not the notes': other zones go beside `TrekNotes` in the same private
/// database (docs/PHONE_STANDALONE.md plans `PhoneThreads`), through the same entitlement and the
/// zone-taking helpers in `ck` (`zone_id`, `record_id`, `make_zone`).
pub const CONTAINER: &str = "iCloud.dev.trek.Trek";
/// The zone the notes go in: the phone's subscription watches it alone.
pub const ZONE: &str = "TrekNotes";
pub const NOTE_TYPE: &str = "TrekNote";
pub const ACK_TYPE: &str = "TrekAck";
/// The phone's subscription on the zone.
pub const SUBSCRIPTION: &str = "trek-notes";
/// The phone's "here" record (a `TrekAck`, in the notes zone), written by Trek on iPhone each
/// time it turns iCloud notifications on, with what it knows of itself in `note`. It's what tells
/// the Mac a phone listens, beside the phone's subscription itself (which the Mac can see too).
/// Neither existed on the first TestFlight build: Production refused the subscription, and the
/// phone said "On" anyway (ios/docs/APP_STORE.md, "iCloud").
pub const PHONE_RECORD: &str = "phone";
/// APNs takes a collapse id of at most 64 bytes, and refuses a push with a longer one.
const COLLAPSE_MAX: usize = 64;

/// Deliveries the phone acknowledged in a row before ntfy stops getting every note too.
pub const PROVEN_AFTER: u32 = 3;
/// How long a note may wait for the phone's ack before iCloud counts as unproven again (and the
/// note is deleted: it has done what it could).
pub const ACK_WITHIN: Duration = Duration::from_secs(10 * 60);
/// How often the Mac asks again whether iCloud is signed in and a phone listens, and settles the
/// notes waiting for an ack.
const CHECK_EVERY: Duration = Duration::from_secs(5 * 60);

/// Whether this Mac can send through iCloud, as last asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Not asked yet.
    Unknown,
    /// This build can't use iCloud (not Trek's Developer ID build, or not a Mac).
    Unavailable,
    /// No iCloud account on this Mac, or it's restricted.
    NoAccount,
    /// Signed in, but no Trek on iPhone on this Apple Account has turned iCloud notifications on.
    NoPhone,
    Ready,
}

static STATUS: AtomicU8 = AtomicU8::new(0);

fn to_u8(s: Status) -> u8 {
    match s {
        Status::Unknown => 0,
        Status::Unavailable => 1,
        Status::NoAccount => 2,
        Status::NoPhone => 3,
        Status::Ready => 4,
    }
}

fn from_u8(v: u8) -> Status {
    match v {
        1 => Status::Unavailable,
        2 => Status::NoAccount,
        3 => Status::NoPhone,
        4 => Status::Ready,
        _ => Status::Unknown,
    }
}

pub fn status() -> Status {
    from_u8(STATUS.load(Ordering::Relaxed))
}

fn set_status(s: Status) {
    STATUS.store(to_u8(s), Ordering::Relaxed);
}

/// Notes go through iCloud now.
pub fn ready() -> bool {
    status() == Status::Ready
}

/// One note as its record says it. `heading`/`body` go encrypted, and only with names on.
#[derive(Debug, Clone, PartialEq)]
pub struct CloudNote {
    /// The record's name: unique, so two notes never overwrite each other.
    pub name: String,
    pub kind: &'static str,
    /// The alert's words as Apple shows them before the phone has decrypted anything.
    pub summary: String,
    pub thread: Option<String>,
    pub host: String,
    /// A newer note about the same thread replaces the older one on the phone.
    pub collapse: String,
    pub heading: Option<String>,
    pub body: Option<String>,
}

impl CloudNote {
    /// The record for `note`. `names`: the thread's title and project may go (sealed).
    pub fn of(note: &crate::push::Note, thread: Option<&str>, host: &str, names: bool) -> Self {
        Self {
            name: format!("{host}-{}", uuid::Uuid::new_v4().simple()),
            kind: note.kind,
            summary: note.plain.clone(),
            thread: thread.map(str::to_string),
            host: host.to_string(),
            collapse: collapse_id(match thread {
                Some(t) => format!("{host}:{t}"),
                None => host.to_string(),
            }),
            heading: names.then(|| note.title.clone()),
            body: names.then(|| note.message.clone()),
        }
    }
}

/// `id` as APNs takes it: as it is when short enough, else a hash of it (still one per thread).
fn collapse_id(id: String) -> String {
    if id.len() <= COLLAPSE_MAX {
        return id;
    }
    use sha2::{Digest, Sha256};
    let hash = Sha256::digest(id.as_bytes());
    hash.iter().take(16).map(|b| format!("{b:02x}")).collect()
}

/// What the Mac remembers of the notes it sent through iCloud: how many acks in a row, and the
/// notes still waiting for one. Kept in the data folder (`mobile/icloud.json`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ledger {
    pub acked: u32,
    pub pending: Vec<Pending>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pending {
    pub name: String,
    /// Seconds since the Unix epoch.
    pub at: u64,
}

/// What to do about one waiting note.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Settle {
    /// The phone acknowledged it: count it, delete it and its ack.
    Acked,
    /// Too long without an ack: iCloud is unproven again; delete the note.
    Lapsed,
    /// Still within its time: ask again later.
    Wait,
}

impl Ledger {
    /// Delivered often enough that ntfy needn't get every note too.
    pub fn proven(&self) -> bool {
        self.acked >= PROVEN_AFTER
    }

    pub fn sent(&mut self, name: String, now: u64) {
        self.pending.push(Pending { name, at: now });
    }

    /// What to do about `p`, whose ack is there or not, at `now`.
    pub fn verdict(p: &Pending, acked: bool, now: u64) -> Settle {
        if acked {
            Settle::Acked
        } else if now.saturating_sub(p.at) >= ACK_WITHIN.as_secs() {
            Settle::Lapsed
        } else {
            Settle::Wait
        }
    }

    /// Apply a verdict about the note `name`.
    pub fn settle(&mut self, name: &str, verdict: Settle) {
        match verdict {
            Settle::Wait => return,
            Settle::Acked => self.acked = self.acked.saturating_add(1),
            Settle::Lapsed => self.acked = 0,
        }
        self.pending.retain(|p| p.name != name);
    }
}

fn ledger_path() -> std::path::PathBuf {
    trek_core::paths::data_dir()
        .join("mobile")
        .join("icloud.json")
}

fn ledger() -> &'static std::sync::Mutex<Ledger> {
    static LEDGER: OnceLock<std::sync::Mutex<Ledger>> = OnceLock::new();
    LEDGER.get_or_init(|| {
        let read = std::fs::read(ledger_path())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        std::sync::Mutex::new(read)
    })
}

fn save_ledger(l: &Ledger) {
    let path = ledger_path();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(bytes) = serde_json::to_vec_pretty(l) {
        let _ = std::fs::write(path, bytes);
    }
}

/// Whether iCloud has proven itself (ntfy then gets only what iCloud couldn't take).
pub fn proven() -> bool {
    ledger().lock().map(|l| l.proven()).unwrap_or(false)
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Start asking, once per run: now, then every few minutes, whether iCloud is signed in and a
/// phone listens, settling the notes that wait for an ack as it goes. Nothing at all in a build
/// that can't use iCloud.
pub fn start() {
    static STARTED: OnceLock<()> = OnceLock::new();
    if cfg!(any(test, feature = "test-support")) {
        return;
    }
    STARTED.get_or_init(|| {
        trek_core::runtime().spawn(async {
            loop {
                refresh().await;
                if status() == Status::Unavailable {
                    return;
                }
                tidy().await;
                tokio::time::sleep(CHECK_EVERY).await;
            }
        });
    });
}

/// Ask iCloud now (account, the phone's subscription) and keep the answer for [`status`].
pub async fn refresh() -> Status {
    let s = ck::check().await;
    set_status(s);
    s
}

/// What iCloud says about this Mac and the phone, for comparing with the phone's own
/// (Settings › Through iCloud, held down): this Mac's iCloud user, the phone's "here" record and
/// whether the phone's subscription can be seen. Same user on both, or no note can arrive.
pub async fn whoami() -> String {
    let status = refresh().await;
    let user = ck::user_record()
        .await
        .unwrap_or_else(|e| format!("unknown ({})", e.message));
    let phone = match ck::fetch_note(PHONE_RECORD).await {
        Ok(Some(n)) => n,
        Ok(None) => "none".into(),
        Err(e) => format!("unknown ({})", e.message),
    };
    let sub = match ck::subscription_seen().await {
        Ok(b) => b.to_string(),
        Err(e) => format!("unknown ({})", e.message),
    };
    let pending = ledger()
        .lock()
        .map(|l| (l.acked, l.pending.len()))
        .unwrap_or_default();
    format!(
        "status {status:?}; user {user}; container {CONTAINER} (Production); phone {phone}; phone's subscription seen {sub}; acked {} in a row, {} waiting",
        pending.0, pending.1
    )
}

/// Settle every note waiting for an ack: the acknowledged ones count and go, with their acks;
/// the ones too long unacknowledged go and make iCloud unproven again.
pub async fn tidy() {
    let waiting = ledger()
        .lock()
        .map(|l| l.pending.clone())
        .unwrap_or_default();
    if waiting.is_empty() {
        return;
    }
    let now = now_secs();
    for p in waiting {
        let acked = match ck::ack_exists(&p.name).await {
            Ok(a) => a,
            // Can't tell now (offline): ask next time, unless it has waited too long anyway.
            Err(e) => {
                tracing::debug!("icloud: ack of {}: {}", p.name, e.message);
                false
            }
        };
        let verdict = Ledger::verdict(&p, acked, now);
        if verdict == Settle::Wait {
            continue;
        }
        ck::delete(&p.name).await;
        if verdict == Settle::Acked {
            ck::delete(&ack_name(&p.name)).await;
        }
        if let Ok(mut l) = ledger().lock() {
            l.settle(&p.name, verdict);
            save_ledger(&l);
        }
    }
}

/// The ack record's name for the note `name`: one per note, whichever phone wrote it.
pub fn ack_name(name: &str) -> String {
    format!("ack-{name}")
}

/// How long after a try that failed the next one goes.
const RETRIES: [Duration; 2] = [Duration::from_secs(4), Duration::from_secs(20)];

/// Save `note` (`tries` times in all, when what failed may pass), and remember it for its ack.
pub async fn send(note: CloudNote, tries: usize) -> Result<(), String> {
    let mut waits = RETRIES.iter().take(tries.saturating_sub(1));
    loop {
        match ck::save(&note).await {
            Ok(()) => break,
            Err(e) if e.passing() => match waits.next() {
                Some(wait) => tokio::time::sleep(*wait).await,
                None => return Err(format!("iCloud: {}", e.message)),
            },
            Err(e) => {
                // Signed out since the last check: stay off iCloud until it says otherwise.
                if e.signed_out() {
                    set_status(Status::NoAccount);
                }
                return Err(format!("iCloud: {}", e.message));
            }
        }
    }
    if let Ok(mut l) = ledger().lock() {
        l.sent(note.name, now_secs());
        save_ledger(&l);
    }
    Ok(())
}

/// Why CloudKit refused, by its error code (`CKErrorCode`).
#[derive(Debug, Clone)]
pub struct Fail {
    pub code: isize,
    pub message: String,
}

impl Fail {
    /// The network, or a busy server: another try may pass.
    fn passing(&self) -> bool {
        // NetworkUnavailable, NetworkFailure, ServiceUnavailable, RequestRateLimited, ZoneBusy.
        matches!(self.code, 3 | 4 | 6 | 7 | 23)
    }

    /// NotAuthenticated: no iCloud account (any more).
    fn signed_out(&self) -> bool {
        self.code == 9
    }

    /// UnknownItem, ZoneNotFound, UserDeletedZone: what was asked for isn't there.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    fn missing(&self) -> bool {
        matches!(self.code, 11 | 26 | 28)
    }
}

#[cfg(target_os = "macos")]
mod ck {
    use super::{CONTAINER, CloudNote, Fail, NOTE_TYPE, SUBSCRIPTION, Status, ZONE};
    use block2::RcBlock;
    use objc2::AllocAnyThread;
    use objc2::rc::Retained;
    use objc2::runtime::ProtocolObject;
    use objc2_cloud_kit::{
        CKAccountStatus, CKContainer, CKCurrentUserDefaultName, CKDatabase, CKRecord, CKRecordID,
        CKRecordKeyValueSetting, CKRecordZone, CKRecordZoneID, CKSubscription,
    };
    use objc2_foundation::{NSArray, NSError, NSString};
    use std::ffi::c_void;
    use std::sync::Mutex;
    use tokio::sync::oneshot;

    #[link(name = "Security", kind = "framework")]
    unsafe extern "C" {
        fn SecTaskCreateFromSelf(allocator: *const c_void) -> *const c_void;
        fn SecTaskCopyValueForEntitlement(
            task: *const c_void,
            entitlement: *const c_void,
            error: *mut *const c_void,
        ) -> *const c_void;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFRelease(value: *const c_void);
    }

    /// Whether this process is signed with the iCloud entitlement for Trek's container. CloudKit
    /// stops the whole app (an exception) when asked for a container it isn't entitled to, so
    /// nothing touches it without this.
    fn entitled() -> bool {
        static ENTITLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *ENTITLED.get_or_init(|| unsafe {
            let task = SecTaskCreateFromSelf(std::ptr::null());
            if task.is_null() {
                return false;
            }
            let key = NSString::from_str("com.apple.developer.icloud-container-identifiers");
            let value = SecTaskCopyValueForEntitlement(
                task,
                Retained::as_ptr(&key).cast(),
                std::ptr::null_mut(),
            );
            CFRelease(task);
            if value.is_null() {
                return false;
            }
            // A CFArray of CFStrings, toll-free bridged.
            let ids: Option<Retained<NSArray<NSString>>> =
                Retained::from_raw(value as *mut NSArray<NSString>);
            ids.is_some_and(|ids| ids.iter().any(|s| s.to_string() == CONTAINER))
        })
    }

    fn database() -> Retained<CKDatabase> {
        unsafe {
            CKContainer::containerWithIdentifier(&NSString::from_str(CONTAINER))
                .privateCloudDatabase()
        }
    }

    /// A zone of the user's private database in Trek's container.
    fn zone_id(zone: &str) -> Retained<CKRecordZoneID> {
        unsafe {
            CKRecordZoneID::initWithZoneName_ownerName(
                CKRecordZoneID::alloc(),
                &NSString::from_str(zone),
                CKCurrentUserDefaultName,
            )
        }
    }

    fn record_id(zone: &str, name: &str) -> Retained<CKRecordID> {
        unsafe {
            CKRecordID::initWithRecordName_zoneID(
                CKRecordID::alloc(),
                &NSString::from_str(name),
                &zone_id(zone),
            )
        }
    }

    fn fail(e: &NSError) -> Fail {
        Fail {
            code: e.code(),
            message: e.localizedDescription().to_string(),
        }
    }

    /// A completion handler's one answer, handed to the async side.
    fn answer<T: Send + 'static>() -> (impl Fn(T) + 'static, oneshot::Receiver<T>) {
        let (tx, rx) = oneshot::channel();
        let tx = Mutex::new(Some(tx));
        (
            move |v| {
                if let Some(tx) = tx.lock().ok().and_then(|mut t| t.take()) {
                    let _ = tx.send(v);
                }
            },
            rx,
        )
    }

    async fn wait<T>(rx: oneshot::Receiver<Result<T, Fail>>) -> Result<T, Fail> {
        rx.await.unwrap_or_else(|_| {
            Err(Fail {
                code: -1,
                message: "iCloud didn't answer".into(),
            })
        })
    }

    pub async fn check() -> Status {
        if !entitled() {
            return Status::Unavailable;
        }
        let rx = {
            let (send, rx) = answer::<CKAccountStatus>();
            let block = RcBlock::new(move |s: CKAccountStatus, _e: *mut NSError| send(s));
            unsafe {
                CKContainer::containerWithIdentifier(&NSString::from_str(CONTAINER))
                    .accountStatusWithCompletionHandler(&block)
            };
            rx
        };
        match rx.await {
            Ok(CKAccountStatus::Available) => {}
            Ok(_) => return Status::NoAccount,
            Err(_) => return Status::Unknown,
        }
        // The phone's "here" record, or else its subscription.
        let here = match fetch_note(super::PHONE_RECORD).await {
            Ok(n) => n.is_some(),
            Err(e) if e.signed_out() => return Status::NoAccount,
            Err(e) => {
                tracing::info!("icloud: couldn't ask for the phone: {}", e.message);
                return Status::Unknown;
            }
        };
        if here || subscription_seen().await.unwrap_or(false) {
            Status::Ready
        } else {
            Status::NoPhone
        }
    }

    /// Whether the phone's subscription is to be seen from here.
    pub async fn subscription_seen() -> Result<bool, Fail> {
        if !entitled() {
            return Ok(false);
        }
        let rx = {
            let (send, rx) = answer::<Result<bool, Fail>>();
            let block = RcBlock::new(move |s: *mut CKSubscription, e: *mut NSError| {
                send(match unsafe { e.as_ref() } {
                    Some(e) if e.code() == 11 || e.code() == 26 || e.code() == 28 => Ok(false),
                    Some(e) => Err(fail(e)),
                    None => Ok(!s.is_null()),
                })
            });
            unsafe {
                database().fetchSubscriptionWithID_completionHandler(
                    &NSString::from_str(SUBSCRIPTION),
                    &block,
                )
            };
            rx
        };
        wait(rx).await
    }

    /// This Mac's iCloud user, as CloudKit names it in this container (`_` and 32 hex digits).
    pub async fn user_record() -> Result<String, Fail> {
        if !entitled() {
            return Err(Fail {
                code: -1,
                message: "this build of Trek can't use iCloud".into(),
            });
        }
        let rx = {
            let (send, rx) = answer::<Result<String, Fail>>();
            let block = RcBlock::new(move |id: *mut CKRecordID, e: *mut NSError| {
                send(match (unsafe { e.as_ref() }, unsafe { id.as_ref() }) {
                    (Some(e), _) => Err(fail(e)),
                    (None, Some(id)) => Ok(unsafe { id.recordName() }.to_string()),
                    (None, None) => Err(Fail {
                        code: -1,
                        message: "no user".into(),
                    }),
                })
            });
            unsafe {
                CKContainer::containerWithIdentifier(&NSString::from_str(CONTAINER))
                    .fetchUserRecordIDWithCompletionHandler(&block)
            };
            rx
        };
        wait(rx).await
    }

    /// The `note` field of the record `name` in the zone (empty when it has none), or None when
    /// there's no such record (or no zone yet).
    pub async fn fetch_note(name: &str) -> Result<Option<String>, Fail> {
        if !entitled() {
            return Ok(None);
        }
        let rx = {
            let (send, rx) = answer::<Result<Option<String>, Fail>>();
            let block = RcBlock::new(move |r: *mut CKRecord, e: *mut NSError| {
                send(match (unsafe { e.as_ref() }, unsafe { r.as_ref() }) {
                    (Some(e), _) if e.code() == 11 || e.code() == 26 || e.code() == 28 => Ok(None),
                    (Some(e), _) => Err(fail(e)),
                    (None, None) => Ok(None),
                    (None, Some(r)) => {
                        let v = unsafe { r.objectForKey(&NSString::from_str("note")) };
                        let text = v
                            .as_deref()
                            .and_then(|v| {
                                let any: &objc2::runtime::AnyObject = v.as_ref();
                                any.downcast_ref::<NSString>().map(|s| s.to_string())
                            })
                            .unwrap_or_default();
                        Ok(Some(text))
                    }
                })
            });
            unsafe {
                database().fetchRecordWithID_completionHandler(&record_id(ZONE, name), &block)
            };
            rx
        };
        wait(rx).await
    }

    fn set(record: &CKRecord, key: &str, value: &str) {
        let v = NSString::from_str(value);
        unsafe {
            record.setObject_forKeyedSubscript(
                Some(ProtocolObject::from_ref(&*v)),
                &NSString::from_str(key),
            )
        };
    }

    fn seal(record: &CKRecord, key: &str, value: &str) {
        let v = NSString::from_str(value);
        unsafe {
            record.encryptedValues().setObject_forKeyedSubscript(
                Some(ProtocolObject::from_ref(&*v)),
                &NSString::from_str(key),
            )
        };
    }

    fn save_once(note: &CloudNote) -> oneshot::Receiver<Result<(), Fail>> {
        let record = unsafe {
            CKRecord::initWithRecordType_recordID(
                CKRecord::alloc(),
                &NSString::from_str(NOTE_TYPE),
                &record_id(ZONE, &note.name),
            )
        };
        set(&record, "kind", note.kind);
        set(&record, "summary", &note.summary);
        if let Some(t) = &note.thread {
            set(&record, "thread", t);
        }
        set(&record, "host", &note.host);
        set(&record, "collapse", &note.collapse);
        if let Some(h) = &note.heading {
            seal(&record, "heading", h);
        }
        if let Some(b) = &note.body {
            seal(&record, "body", b);
        }
        let (send, rx) = answer::<Result<(), Fail>>();
        let block = RcBlock::new(move |_r: *mut CKRecord, e: *mut NSError| {
            send(match unsafe { e.as_ref() } {
                Some(e) => Err(fail(e)),
                None => Ok(()),
            })
        });
        unsafe { database().saveRecord_completionHandler(&record, &block) };
        rx
    }

    /// Make a zone (saving one that exists already is fine).
    fn make_zone(zone: &str) -> oneshot::Receiver<Result<(), Fail>> {
        let zone = unsafe { CKRecordZone::initWithZoneID(CKRecordZone::alloc(), &zone_id(zone)) };
        let (send, rx) = answer::<Result<(), Fail>>();
        let block = RcBlock::new(move |_z: *mut CKRecordZone, e: *mut NSError| {
            send(match unsafe { e.as_ref() } {
                Some(e) => Err(fail(e)),
                None => Ok(()),
            })
        });
        unsafe { database().saveRecordZone_completionHandler(&zone, &block) };
        rx
    }

    /// Save the note; the zone is made the first time it's missing.
    pub async fn save(note: &CloudNote) -> Result<(), Fail> {
        if !entitled() {
            return Err(Fail {
                code: -1,
                message: "this build of Trek can't use iCloud".into(),
            });
        }
        match wait(save_once(note)).await {
            Err(e) if matches!(e.code, 26 | 28) => {
                wait(make_zone(ZONE)).await?;
                wait(save_once(note)).await
            }
            other => other,
        }
    }

    pub async fn ack_exists(name: &str) -> Result<bool, Fail> {
        Ok(fetch_note(&super::ack_name(name)).await?.is_some())
    }

    /// Delete a record of the zone; one that's gone already is fine.
    pub async fn delete(name: &str) {
        if !entitled() {
            return;
        }
        let rx = {
            let (send, rx) = answer::<Result<(), Fail>>();
            let block = RcBlock::new(move |_r: *mut CKRecordID, e: *mut NSError| {
                send(match unsafe { e.as_ref() } {
                    Some(e) => Err(fail(e)),
                    None => Ok(()),
                })
            });
            unsafe {
                database().deleteRecordWithID_completionHandler(&record_id(ZONE, name), &block)
            };
            rx
        };
        if let Err(e) = wait(rx).await
            && !e.missing()
        {
            tracing::debug!("icloud: couldn't delete {name}: {}", e.message);
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod ck {
    use super::{CloudNote, Fail, Status};

    pub async fn check() -> Status {
        Status::Unavailable
    }
    pub async fn save(_: &CloudNote) -> Result<(), Fail> {
        Err(Fail {
            code: -1,
            message: "iCloud is for Macs".into(),
        })
    }
    pub async fn ack_exists(_: &str) -> Result<bool, Fail> {
        Ok(false)
    }
    pub async fn delete(_: &str) {}
    pub async fn fetch_note(_: &str) -> Result<Option<String>, Fail> {
        Ok(None)
    }
    pub async fn subscription_seen() -> Result<bool, Fail> {
        Ok(false)
    }
    pub async fn user_record() -> Result<String, Fail> {
        Err(Fail {
            code: -1,
            message: "iCloud is for Macs".into(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(names: bool) -> CloudNote {
        let n = crate::push::note_for(
            "",
            "Needs your approval: Rotate the key",
            Some("t1"),
            Some("api"),
            names,
            "m1",
        );
        CloudNote::of(&n, Some("t1"), "m1", names)
    }

    #[test]
    fn with_names_off_nothing_named_goes_to_icloud() {
        let n = note(false);
        assert_eq!(n.kind, "approval");
        assert_eq!(n.summary, "A thread needs your approval");
        assert_eq!((n.heading, n.body), (None, None));
        assert_eq!(n.thread.as_deref(), Some("t1"));
        assert_eq!(n.collapse, "m1:t1");
    }

    #[test]
    fn with_names_on_the_names_go_sealed_and_the_summary_stays_plain() {
        let n = note(true);
        // What Apple shows before the phone decrypts: the same words as with names off.
        assert_eq!(n.summary, "A thread needs your approval");
        assert_eq!(n.heading.as_deref(), Some("Trek · api"));
        assert_eq!(
            n.body.as_deref(),
            Some("Needs your approval: Rotate the key")
        );
    }

    #[test]
    fn a_collapse_id_stays_within_apnss_64_bytes() {
        assert_eq!(collapse_id("m1:t1".into()), "m1:t1");
        let long = format!("{}:{}", "h".repeat(24), "t".repeat(60));
        let id = collapse_id(long.clone());
        assert!(id.len() <= COLLAPSE_MAX);
        assert_eq!(
            id,
            collapse_id(long),
            "the same thread collapses with itself"
        );
    }

    #[test]
    fn each_note_has_a_record_of_its_own() {
        assert_ne!(note(false).name, note(false).name);
        assert!(note(false).name.starts_with("m1-"));
    }

    #[test]
    fn ntfy_steps_back_after_three_acks_and_returns_after_one_lapse() {
        let mut l = Ledger::default();
        assert!(!l.proven());
        for i in 0..PROVEN_AFTER {
            l.sent(format!("n{i}"), 100);
            let p = l.pending.last().unwrap().clone();
            l.settle(&p.name, Ledger::verdict(&p, true, 101));
        }
        assert!(l.proven());
        assert!(l.pending.is_empty());

        l.sent("late".into(), 1_000);
        let p = l.pending[0].clone();
        // Within its time without an ack: nothing changes.
        assert_eq!(Ledger::verdict(&p, false, 1_000 + 60), Settle::Wait);
        l.settle(&p.name, Settle::Wait);
        assert!(l.proven());
        assert_eq!(l.pending.len(), 1);
        // Past it: unproven again, and the note goes.
        let lapsed = Ledger::verdict(&p, false, 1_000 + ACK_WITHIN.as_secs());
        assert_eq!(lapsed, Settle::Lapsed);
        l.settle(&p.name, lapsed);
        assert!(!l.proven());
        assert!(l.pending.is_empty());
    }

    #[test]
    fn the_ledger_reads_back_what_it_wrote_and_tolerates_an_old_file() {
        let mut l = Ledger {
            acked: 2,
            ..Ledger::default()
        };
        l.sent("a".into(), 5);
        let json = serde_json::to_string(&l).unwrap();
        assert_eq!(serde_json::from_str::<Ledger>(&json).unwrap(), l);
        assert_eq!(
            serde_json::from_str::<Ledger>("{}").unwrap(),
            Ledger::default()
        );
    }

    #[test]
    fn status_round_trips() {
        for s in [
            Status::Unknown,
            Status::Unavailable,
            Status::NoAccount,
            Status::NoPhone,
            Status::Ready,
        ] {
            assert_eq!(from_u8(to_u8(s)), s);
        }
    }

    #[test]
    fn only_passing_failures_are_tried_again() {
        let f = |code| Fail {
            code,
            message: String::new(),
        };
        assert!(f(4).passing());
        assert!(f(7).passing());
        assert!(!f(9).passing());
        assert!(f(9).signed_out());
        assert!(f(11).missing());
        assert!(!f(10).missing());
    }
}
