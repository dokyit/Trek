//! The phone server announced through Avahi, the mDNS responder of most Linux desktops, over the
//! system bus (`org.freedesktop.Avahi`). Avahi withdraws what a client announced when the client
//! asks, or leaves the bus, so a Trek that ends in any way leaves no record behind.
//!
//! A thread of its own holds the registration: it waits on the bus, which the UI mustn't. It
//! announces again when Avahi restarts or gives the computer another name on the network, takes
//! the name Avahi offers where another service has this one's (a phone goes by the record's id,
//! not its name), and starts announcing when Avahi appears later. Without a system bus or Avahi
//! nothing is announced, which the log says once and the phone's settings say meanwhile
//! (`Registration::unheard`): a phone then knows only the addresses it was given.

use super::SERVICE;
use futures::StreamExt as _;
use futures::future::{Either, select};
use std::pin::pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use zbus::zvariant::{ObjectPath, OwnedObjectPath};
use zbus::{Connection, MatchRule, Message, MessageStream};

const AVAHI: &str = "org.freedesktop.Avahi";
const SERVER: &str = "org.freedesktop.Avahi.Server";
const GROUP: &str = "org.freedesktop.Avahi.EntryGroup";
/// Every network interface, and both IPv4 and IPv6 (`AVAHI_IF_UNSPEC`, `AVAHI_PROTO_UNSPEC`).
pub const ANY: i32 = -1;

/// Avahi's states for its server (`AVAHI_SERVER_RUNNING`) and for a client's records
/// (`AVAHI_ENTRY_GROUP_*`).
const SERVER_RUNNING: i32 = 2;
const GROUP_ESTABLISHED: i32 = 2;
const GROUP_COLLISION: i32 = 3;
const GROUP_FAILURE: i32 = 4;

/// The longest one call may take (Avahi is started by its first caller on some systems).
const CALL_WITHIN: Duration = Duration::from_secs(10);

/// A name that's taken is tried again this often before another is taken: the record Trek took
/// back a moment ago (the network's address changed) may still have it.
const SAME_NAME_TRIES: u32 = 4;
const TRY_AGAIN_IN: Duration = Duration::from_millis(250);
/// The most other names taken, so a network where every name is claimed is left alone.
const NAMES_MAX: u32 = 32;

/// The server announced, until this is dropped.
pub struct Registration {
    /// Closed as it's dropped, which the thread waits for.
    _stop: async_channel::Sender<()>,
    /// Avahi doesn't answer.
    unheard: Arc<AtomicBool>,
}

/// What is announced.
struct Service {
    name: String,
    port: u16,
    txt: Vec<Vec<u8>>,
    /// Other names taken so far.
    renamed: u32,
}

impl Registration {
    /// Announce the server on `port`. `None` only where no thread can be started: whether
    /// Avahi took it comes later, and is the thread's to see to.
    pub fn new(name: &str, host_id: &str, port: u16) -> Option<Self> {
        let service = Service {
            name: label(name),
            port,
            txt: super::entries(host_id, name)
                .map(String::into_bytes)
                .to_vec(),
            renamed: 0,
        };
        let (stop, stopped) = async_channel::bounded(1);
        let unheard = Arc::new(AtomicBool::new(false));
        let says = unheard.clone();
        std::thread::Builder::new()
            .name("trek-mdns".into())
            .spawn(move || {
                futures::executor::block_on(async move {
                    match system_bus(CALL_WITHIN).await {
                        Ok(bus) => announce(&bus, service, stopped, &says).await,
                        Err(e) => {
                            says.store(true, Ordering::Relaxed);
                            not_announced(&e);
                        }
                    }
                });
            })
            .inspect_err(|e| tracing::warn!("phone server: no thread to announce it with: {e}"))
            .ok()?;
        Some(Self {
            _stop: stop,
            unheard,
        })
    }

    /// Whether Avahi doesn't answer, so nothing is announced (until it does).
    pub fn unheard(&self) -> bool {
        self.unheard.load(Ordering::Relaxed)
    }
}

/// The system bus, each call on it answered `within` that long or failed.
pub async fn system_bus(within: Duration) -> zbus::Result<Connection> {
    zbus::connection::Builder::system()?
        .method_timeout(within)
        .build()
        .await
}

fn not_announced(e: &zbus::Error) {
    tracing::info!(
        "phone server: not announced on the network, as Avahi doesn't answer ({e}); phones know the addresses they were given"
    );
}

/// `name` as a DNS-SD instance: one label, so 63 bytes at most, cut at a character boundary.
fn label(name: &str) -> String {
    let name = name.replace('\0', "");
    let mut end = name.trim().len().min(63);
    while !name.trim().is_char_boundary(end) {
        end -= 1;
    }
    match name.trim()[..end].trim_end() {
        "" => "Trek".to_string(),
        name => name.to_string(),
    }
}

/// What a signal means for the record.
#[derive(Debug, PartialEq, Eq)]
enum Change {
    Nothing,
    /// Avahi started, or gave the computer its name on the network: announce (again).
    Again,
    /// Another service on the network has the name.
    Rename,
    /// Avahi went.
    Gone,
}

/// Announce `service` on `bus` until `stopped` closes, then take it back. `unheard`: whether Avahi
/// doesn't answer meanwhile.
async fn announce(
    bus: &Connection,
    mut service: Service,
    stopped: async_channel::Receiver<()>,
    unheard: &AtomicBool,
) {
    let mut signals = match signals(bus).await {
        Ok(signals) => signals,
        Err(e) => {
            unheard.store(true, Ordering::Relaxed);
            return not_announced(&e);
        }
    };
    let mut stopped = pin!(stopped.recv());
    let mut said = false;
    loop {
        let group = match register(bus, &mut service).await {
            Ok(group) => Some(group),
            Err(e) => {
                // Once: Avahi may come and go, and a computer without it is an ordinary one.
                if !std::mem::replace(&mut said, true) {
                    not_announced(&e);
                }
                unheard.store(!refused(&e), Ordering::Relaxed);
                None
            }
        };
        if group.is_some() {
            unheard.store(false, Ordering::Relaxed);
        }
        let change = loop {
            match select(stopped.as_mut(), signals.next()).await {
                Either::Left(_) | Either::Right((None, _)) => break None,
                Either::Right((Some(message), _)) => {
                    let change = message.map_or(Change::Nothing, |m| {
                        change(&m, group.as_ref().map(|g| g.as_ref()))
                    });
                    match change {
                        Change::Nothing => {}
                        Change::Gone => unheard.store(true, Ordering::Relaxed),
                        Change::Rename if service.renamed >= NAMES_MAX => {}
                        change => break Some(change),
                    }
                }
            }
        };
        if let Some(group) = &group {
            free(bus, group).await;
        }
        match change {
            None => return,
            Some(Change::Rename) => {
                if let Err(e) = rename(bus, &mut service).await {
                    tracing::warn!("phone server: Avahi gave no other name to announce ({e})");
                }
            }
            Some(_) => {}
        }
    }
}

/// Avahi's signals, and the bus's when Avahi comes or goes.
async fn signals(bus: &Connection) -> zbus::Result<futures::stream::SelectAll<MessageStream>> {
    let rule = |interface: &'static str, member: &'static str| {
        Ok::<_, zbus::Error>(
            MatchRule::builder()
                .msg_type(zbus::message::Type::Signal)
                .interface(interface)?
                .member(member)?,
        )
    };
    let owner = rule("org.freedesktop.DBus", "NameOwnerChanged")?
        .sender("org.freedesktop.DBus")?
        .add_arg(AVAHI)?;
    let mut all = futures::stream::SelectAll::new();
    for rule in [
        owner,
        rule(SERVER, "StateChanged")?,
        rule(GROUP, "StateChanged")?,
    ] {
        all.push(MessageStream::for_match_rule(rule.build(), bus, None).await?);
    }
    Ok(all)
}

/// What signal `message` means for the record in `group`.
fn change(message: &Message, group: Option<ObjectPath<'_>>) -> Change {
    let header = message.header();
    let state = || {
        message
            .body()
            .deserialize::<(i32, String)>()
            .unwrap_or_default()
    };
    match header.interface().map(|i| i.as_str()) {
        Some("org.freedesktop.DBus") => match message.body().deserialize::<(&str, &str, &str)>() {
            Ok((AVAHI, _, "")) => Change::Gone,
            Ok((AVAHI, ..)) => Change::Again,
            _ => Change::Nothing,
        },
        Some(SERVER) if state().0 == SERVER_RUNNING => Change::Again,
        Some(GROUP) if header.path().is_some() && header.path() == group.as_ref() => {
            match state() {
                (GROUP_ESTABLISHED, _) => {
                    tracing::info!("phone server: announced on the network");
                    Change::Nothing
                }
                (GROUP_COLLISION, _) => Change::Rename,
                (GROUP_FAILURE, why) => {
                    tracing::warn!("phone server: Avahi couldn't announce it ({why})");
                    Change::Nothing
                }
                _ => Change::Nothing,
            }
        }
        _ => Change::Nothing,
    }
}

/// Give Avahi the record, under another name if this one stays taken. The group of records it's in.
async fn register(bus: &Connection, service: &mut Service) -> zbus::Result<OwnedObjectPath> {
    let mut tries = 0;
    loop {
        let group: OwnedObjectPath = bus
            .call_method(Some(AVAHI), "/", Some(SERVER), "EntryGroupNew", &())
            .await?
            .body()
            .deserialize()?;
        let Err(e) = add(bus, &group, service).await else {
            return Ok(group);
        };
        free(bus, &group).await;
        if !name_taken(&e) || service.renamed >= NAMES_MAX {
            return Err(e);
        }
        tries += 1;
        if tries < SAME_NAME_TRIES {
            // This thread is the registration's alone.
            std::thread::sleep(TRY_AGAIN_IN);
        } else {
            rename(bus, service).await?;
        }
    }
}

async fn add(bus: &Connection, group: &OwnedObjectPath, service: &Service) -> zbus::Result<()> {
    // No flags, the default domain (`.local`), and the computer's own name as the host.
    let record = (
        ANY,
        ANY,
        0u32,
        service.name.as_str(),
        SERVICE,
        "",
        "",
        service.port,
        &service.txt,
    );
    bus.call_method(Some(AVAHI), group, Some(GROUP), "AddService", &record)
        .await?;
    bus.call_method(Some(AVAHI), group, Some(GROUP), "Commit", &())
        .await?;
    Ok(())
}

/// Take a group's records off the network. One Avahi no longer has (it restarted) is gone already.
async fn free(bus: &Connection, group: &OwnedObjectPath) {
    let _ = bus
        .call_method(Some(AVAHI), group, Some(GROUP), "Free", &())
        .await;
}

/// The name Avahi offers in place of a taken one (`Studio #2`).
async fn rename(bus: &Connection, service: &mut Service) -> zbus::Result<()> {
    service.renamed += 1;
    service.name = bus
        .call_method(
            Some(AVAHI),
            "/",
            Some(SERVER),
            "GetAlternativeServiceName",
            &service.name.as_str(),
        )
        .await?
        .body()
        .deserialize()?;
    Ok(())
}

/// Whether it's Avahi itself that said no.
fn refused(e: &zbus::Error) -> bool {
    matches!(e, zbus::Error::MethodError(name, ..) if name.as_str().starts_with("org.freedesktop.Avahi."))
}

fn name_taken(e: &zbus::Error) -> bool {
    matches!(e, zbus::Error::MethodError(name, ..) if name.as_str() == "org.freedesktop.Avahi.CollisionError")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use zbus::object_server::{ObjectServer, SignalEmitter};

    #[test]
    fn a_name_is_one_label_long() {
        assert_eq!(label("Studio"), "Studio");
        assert_eq!(label("  My.PC\0 "), "My.PC");
        assert_eq!(label(" "), "Trek");
        // "é" is two bytes: 31 of them fit in 63.
        assert_eq!(label(&"é".repeat(80)), "é".repeat(31));
    }

    /// What the stand-in for Avahi was asked, in order.
    type Log = Arc<Mutex<Vec<String>>>;

    /// A stand-in for Avahi's server: names in `taken` belong to someone else.
    struct Server {
        log: Log,
        taken: Vec<String>,
        groups: u32,
    }

    struct Group {
        log: Log,
        n: u32,
        taken: Vec<String>,
    }

    #[derive(Debug, zbus::DBusError)]
    #[zbus(prefix = "org.freedesktop.Avahi")]
    enum Fault {
        #[zbus(error)]
        ZBus(zbus::Error),
        CollisionError(String),
    }

    #[zbus::interface(name = "org.freedesktop.Avahi.Server")]
    impl Server {
        async fn entry_group_new(
            &mut self,
            #[zbus(object_server)] objects: &ObjectServer,
        ) -> zbus::fdo::Result<OwnedObjectPath> {
            self.groups += 1;
            let path = format!("/Client/EntryGroup{}", self.groups);
            let group = Group {
                log: self.log.clone(),
                n: self.groups,
                taken: self.taken.clone(),
            };
            objects.at(path.as_str(), group).await?;
            Ok(OwnedObjectPath::try_from(path).expect("a path"))
        }

        fn get_alternative_service_name(&self, name: String) -> String {
            format!("{name} #2")
        }

        #[zbus(signal)]
        async fn state_changed(to: &SignalEmitter<'_>, state: i32, error: &str)
        -> zbus::Result<()>;
    }

    #[zbus::interface(name = "org.freedesktop.Avahi.EntryGroup")]
    impl Group {
        #[allow(clippy::too_many_arguments)]
        fn add_service(
            &self,
            interface: i32,
            protocol: i32,
            flags: u32,
            name: String,
            kind: String,
            domain: String,
            host: String,
            port: u16,
            txt: Vec<Vec<u8>>,
        ) -> Result<(), Fault> {
            if self.taken.contains(&name) {
                return Err(Fault::CollisionError("Local name collision".into()));
            }
            let txt: Vec<_> = txt
                .iter()
                .map(|entry| String::from_utf8_lossy(entry))
                .collect();
            self.log.lock().unwrap().push(format!(
                "{} add {interface} {protocol} {flags} {name}|{kind}|{domain}|{host}|{port} {}",
                self.n,
                txt.join(",")
            ));
            Ok(())
        }

        fn commit(&self) {
            self.log.lock().unwrap().push(format!("{} commit", self.n));
        }

        fn free(&self) {
            self.log.lock().unwrap().push(format!("{} free", self.n));
        }

        #[zbus(signal)]
        async fn state_changed(to: &SignalEmitter<'_>, state: i32, error: &str)
        -> zbus::Result<()>;
    }

    /// Two ends of a bus with the stand-in at one of them.
    async fn with_avahi(taken: &[&str]) -> (Connection, Connection, Log) {
        let log = Log::default();
        let server = Server {
            log: log.clone(),
            taken: taken.iter().map(|t| t.to_string()).collect(),
            groups: 0,
        };
        let (ours, theirs) = zbus::connection::socket::Channel::pair();
        let avahi = zbus::connection::Builder::authenticated_socket(theirs, zbus::Guid::generate())
            .expect("a socket")
            .p2p()
            .serve_at("/", server)
            .expect("the server's path")
            .build();
        let client = zbus::connection::Builder::authenticated_socket(ours, zbus::Guid::generate())
            .expect("a socket")
            .p2p()
            .method_timeout(Duration::from_secs(5))
            .build();
        let (avahi, client) = futures::try_join!(avahi, client).expect("a bus");
        (avahi, client, log)
    }

    /// The stand-in's log once it holds `n` lines.
    fn logged(log: &Log, n: usize) -> Vec<String> {
        for _ in 0..500 {
            let lines = log.lock().unwrap().clone();
            if lines.len() >= n {
                return lines;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("not {n} lines: {:?}", log.lock().unwrap());
    }

    fn studio() -> Service {
        Service {
            name: "Studio".into(),
            port: 7431,
            txt: super::super::entries("abc", "Studio")
                .map(String::into_bytes)
                .to_vec(),
            renamed: 0,
        }
    }

    /// `announce` on a thread of its own, as `Registration` runs it; dropping what's returned ends
    /// it, and gives whether Avahi didn't answer at the last.
    fn announcing(
        client: Connection,
    ) -> (async_channel::Sender<()>, std::thread::JoinHandle<bool>) {
        let (stop, stopped) = async_channel::bounded(1);
        let thread = std::thread::spawn(move || {
            let unheard = AtomicBool::new(false);
            futures::executor::block_on(announce(&client, studio(), stopped, &unheard));
            unheard.into_inner()
        });
        (stop, thread)
    }

    #[test]
    fn a_computer_without_avahi_says_so() {
        futures::executor::block_on(async {
            let (ours, theirs) = zbus::connection::socket::Channel::pair();
            let bus =
                zbus::connection::Builder::authenticated_socket(theirs, zbus::Guid::generate())
                    .expect("a socket")
                    .p2p()
                    .build();
            let client =
                zbus::connection::Builder::authenticated_socket(ours, zbus::Guid::generate())
                    .expect("a socket")
                    .p2p()
                    .method_timeout(Duration::from_millis(200))
                    .build();
            let (_bus, client) = futures::try_join!(bus, client).expect("a bus");
            let (stop, thread) = announcing(client);
            std::thread::sleep(Duration::from_millis(600));
            drop(stop);
            assert!(thread.join().expect("the thread ends"));
        });
    }

    #[test]
    fn the_record_is_announced_again_after_a_change_and_taken_back_at_the_end() {
        let (avahi, client, log) = futures::executor::block_on(with_avahi(&[]));
        let (stop, thread) = announcing(client);
        let record = "add -1 -1 0 Studio|_trek._tcp|||7431 id=abc,name=Studio";
        assert_eq!(logged(&log, 2), [format!("1 {record}"), "1 commit".into()]);

        // Avahi gave the computer another name: the record goes back in, the old one out.
        futures::executor::block_on(async {
            let to = SignalEmitter::new(&avahi, "/").expect("a path");
            Server::state_changed(&to, SERVER_RUNNING, "")
                .await
                .expect("a signal");
        });
        assert_eq!(
            logged(&log, 5)[2..],
            [
                "1 free".to_string(),
                format!("2 {record}"),
                "2 commit".into()
            ]
        );

        // The name turned out to be another computer's; the first group's news is old news.
        futures::executor::block_on(async {
            for group in ["/Client/EntryGroup1", "/Client/EntryGroup2"] {
                let to = SignalEmitter::new(&avahi, group).expect("a path");
                Group::state_changed(&to, GROUP_COLLISION, "")
                    .await
                    .expect("a signal");
            }
        });
        assert_eq!(
            logged(&log, 8)[5..],
            [
                "2 free".to_string(),
                format!("3 {}", record.replace("Studio|", "Studio #2|")),
                "3 commit".into()
            ]
        );

        drop(stop);
        let unheard = thread.join().expect("the thread ends");
        assert_eq!(logged(&log, 9)[8..], ["3 free"]);
        assert!(!unheard, "Avahi answered");
    }

    #[test]
    fn a_name_taken_on_this_computer_is_tried_again_then_changed() {
        let (_avahi, client, log) = futures::executor::block_on(with_avahi(&["Studio"]));
        let (stop, thread) = announcing(client);
        let lines = logged(&log, SAME_NAME_TRIES as usize + 2);
        assert_eq!(
            lines[..SAME_NAME_TRIES as usize],
            ["1 free", "2 free", "3 free", "4 free"]
        );
        assert!(lines[4].contains("Studio #2|"), "{lines:?}");
        drop(stop);
        thread.join().expect("the thread ends");
    }
}
