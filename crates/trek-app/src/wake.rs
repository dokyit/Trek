//! What waking a computer over the network needs of this computer's system
//! (docs/MULTI-MACHINE.md, "Waking a computer"): its adapters, whether it's set to be woken (read,
//! never changed), sending the packet, and staying awake once the network woke it.

use std::net::Ipv4Addr;
use std::time::{Duration, Instant};
use trek_i18n::{Said, said};
use trek_remote as tr;
use trek_remote::WakeCan;
use trek_remote::wake::{Here, Mac};

/// The packet goes again this long after the first time, and once more after as long: a network
/// just reached (a Mac's own Wi-Fi coming back) may have dropped the first.
const AGAIN: Duration = Duration::from_secs(10);

/// An IPv4 address of this computer on a local network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Adapter {
    /// The system's name for it (`en0`, `eth0`, `Ethernet`).
    pub name: String,
    pub mac: Option<Mac>,
    pub ip: Ipv4Addr,
    pub prefix: u8,
    /// On a Mac `info` tells, as only a command does (and `mac`, when the system hides it).
    pub wired: bool,
    /// Real hardware, not a bridge.
    pub physical: bool,
    /// The hardware's own name, as `powercfg` lists it (Windows).
    pub described: String,
}

/// The local networks this computer is on now. Asks the system: off the main thread.
pub fn here() -> Vec<Here> {
    adapters()
        .iter()
        .map(|a| Here {
            ip: a.ip,
            prefix: a.prefix,
        })
        .collect()
}

/// How this computer can be woken. Asks the system: off the main thread.
pub fn info() -> tr::WakeInfo {
    // Windows pauses Trek there until somebody is at the PC (`power`): a packet may light its
    // network up, and Trek still answers nobody. With no adapters, nobody offers to wake it.
    if !cfg!(any(test, feature = "test-support")) && crate::power::pauses() {
        return tr::WakeInfo {
            can: WakeCan::No,
            ..Default::default()
        };
    }
    let mut mine: Vec<Adapter> = adapters();
    #[cfg(all(target_os = "macos", not(any(test, feature = "test-support"))))]
    {
        let ports = asked("/usr/sbin/networksetup", &["-listallhardwareports"]);
        let ports = hardware_ports(&ports.unwrap_or_default());
        for a in &mut mine {
            let port = ports.iter().find(|p| p.device == a.name);
            a.wired = !port.is_some_and(|p| p.wifi);
            // The one built in is the one in use, but for a Wi-Fi network's private address.
            a.mac = a.mac.or(port.and_then(|p| p.mac));
        }
    }
    mine.retain(|a| a.physical && a.mac.is_some());
    // A cable first.
    mine.sort_by_key(|a| !a.wired);
    let (can, turn_on) = best(mine.iter().map(setup));
    tr::WakeInfo {
        adapters: mine
            .iter()
            .filter_map(|a| {
                Some(tr::WakeAdapter {
                    mac: a.mac?.to_string(),
                    ip: a.ip,
                    prefix: a.prefix,
                    wired: a.wired,
                })
            })
            .take(tr::MAX_WAKE_ADAPTERS)
            .collect(),
        can,
        turn_on: turn_on.map(str::to_string),
    }
}

/// Send the packet that wakes the computer with `adapters`, now and twice more in the next
/// seconds. An error is a clause for the user, said when none of the first went out.
pub async fn send(adapters: Vec<tr::WakeAdapter>) -> Result<(), Said> {
    let sending = trek_core::runtime().spawn(async move {
        let here = tokio::task::spawn_blocking(here).await.unwrap_or_default();
        tr::wake::send(&adapters, &here)
            .await
            .map_err(|e| why(&e))?;
        tokio::spawn(async move {
            for _ in 0..2 {
                tokio::time::sleep(AGAIN).await;
                let _ = tr::wake::send(&adapters, &here).await;
            }
        });
        Ok(())
    });
    sending.await.unwrap_or_else(|e| Err(e.to_string().into()))
}

fn why(e: &std::io::Error) -> Said {
    use std::io::ErrorKind::{AddrNotAvailable, HostUnreachable, PermissionDenied};
    match e.kind() {
        AddrNotAvailable => said!("wake-why-not-here"),
        // What macOS answers while Local Network is off for Trek.
        HostUnreachable | PermissionDenied if cfg!(target_os = "macos") => {
            said!("wake-why-local-network")
        }
        _ => said!("wake-why-error", error = e.to_string()),
    }
}

// ---------------------------------------------------------------------------------------------
// Adapters
// ---------------------------------------------------------------------------------------------

/// In tests everything is on the loopback.
#[cfg(any(test, feature = "test-support"))]
fn adapters() -> Vec<Adapter> {
    vec![Adapter {
        name: "lo0".into(),
        mac: Mac::parse("a4:83:e7:00:11:22"),
        ip: Ipv4Addr::LOCALHOST,
        prefix: 8,
        wired: true,
        physical: true,
        described: String::new(),
    }]
}

/// This computer's addresses on local networks: private ones, on no tunnel.
#[cfg(not(any(test, feature = "test-support")))]
fn adapters() -> Vec<Adapter> {
    let mut out = system_adapters();
    out.retain(|a| !crate::remote::is_virtual_or_tunnel(&a.name) && a.ip.is_private());
    out
}

#[cfg(unix)]
#[cfg_attr(any(test, feature = "test-support"), allow(dead_code))]
fn system_adapters() -> Vec<Adapter> {
    let mut macs: std::collections::HashMap<String, Mac> = Default::default();
    let mut found: Vec<(String, Ipv4Addr, u8)> = vec![];
    // SAFETY: getifaddrs hands back a list we only read, then free with freeifaddrs; each address
    // is read as the type its family says it is.
    unsafe {
        let mut list: *mut libc::ifaddrs = std::ptr::null_mut();
        if libc::getifaddrs(&mut list) != 0 {
            return vec![];
        }
        let mut cur = list;
        while !cur.is_null() {
            let ifa = &*cur;
            cur = ifa.ifa_next;
            if ifa.ifa_addr.is_null() {
                continue;
            }
            let name = std::ffi::CStr::from_ptr(ifa.ifa_name)
                .to_string_lossy()
                .into_owned();
            let flags = ifa.ifa_flags as i32;
            match (*ifa.ifa_addr).sa_family as i32 {
                libc::AF_INET
                    if flags & libc::IFF_UP != 0
                        && flags & libc::IFF_BROADCAST != 0
                        && !ifa.ifa_netmask.is_null() =>
                {
                    let ip = (*(ifa.ifa_addr as *const libc::sockaddr_in))
                        .sin_addr
                        .s_addr;
                    let mask = (*(ifa.ifa_netmask as *const libc::sockaddr_in))
                        .sin_addr
                        .s_addr;
                    let prefix = u32::from_be(mask).leading_ones() as u8;
                    found.push((name, Ipv4Addr::from(u32::from_be(ip)), prefix));
                }
                #[cfg(target_os = "macos")]
                libc::AF_LINK => {
                    let link = ifa.ifa_addr as *const libc::sockaddr_dl;
                    // The address follows the interface's name in `sdl_data`. From macOS 27 it's
                    // hidden from apps, and what's there reads as no address (`Mac::new`).
                    if (*link).sdl_alen == 6 {
                        let at = std::ptr::addr_of!((*link).sdl_data)
                            .cast::<u8>()
                            .add((*link).sdl_nlen as usize);
                        if let Some(mac) = Mac::new(std::ptr::read_unaligned(at.cast())) {
                            macs.insert(name, mac);
                        }
                    }
                }
                #[cfg(target_os = "linux")]
                libc::AF_PACKET => {
                    let link = &*(ifa.ifa_addr as *const libc::sockaddr_ll);
                    let [a, b, c, d, e, f, ..] = link.sll_addr;
                    if link.sll_halen == 6
                        && let Some(mac) = Mac::new([a, b, c, d, e, f])
                    {
                        macs.insert(name, mac);
                    }
                }
                _ => {}
            }
        }
        libc::freeifaddrs(list);
    }
    found
        .into_iter()
        .map(|(name, ip, prefix)| Adapter {
            mac: macs.get(&name).copied(),
            wired: !wireless(&name),
            physical: if cfg!(target_os = "macos") {
                name.starts_with("en")
            } else {
                std::path::Path::new("/sys/class/net")
                    .join(&name)
                    .join("device")
                    .exists()
            },
            described: String::new(),
            name,
            ip,
            prefix,
        })
        .collect()
}

/// Whether an interface is Wi-Fi, as Linux lists it (a Mac's are told by `hardware_ports`).
#[cfg(unix)]
#[cfg_attr(any(test, feature = "test-support"), allow(dead_code))]
fn wireless(name: &str) -> bool {
    let net = std::path::Path::new("/sys/class/net").join(name);
    net.join("wireless").exists() || net.join("phy80211").exists()
}

/// One of a Mac's network ports, as `networksetup -listallhardwareports` has it.
#[cfg_attr(
    any(not(target_os = "macos"), feature = "test-support"),
    allow(dead_code)
)]
#[derive(Debug, PartialEq)]
struct Port {
    device: String,
    wifi: bool,
    /// The address built into it.
    mac: Option<Mac>,
}

#[cfg_attr(
    any(not(target_os = "macos"), feature = "test-support"),
    allow(dead_code)
)]
fn hardware_ports(said: &str) -> Vec<Port> {
    let mut wifi = false;
    let mut out: Vec<Port> = vec![];
    for line in said.lines() {
        if let Some(port) = line.strip_prefix("Hardware Port: ") {
            wifi = matches!(port.trim(), "Wi-Fi" | "AirPort");
        } else if let Some(device) = line.strip_prefix("Device: ") {
            out.push(Port {
                device: device.trim().to_string(),
                wifi,
                mac: None,
            });
        } else if let Some(mac) = line.strip_prefix("Ethernet Address: ")
            && let Some(port) = out.last_mut()
        {
            port.mac = Mac::parse(mac.trim());
        }
    }
    out
}

#[cfg(windows)]
#[cfg_attr(any(test, feature = "test-support"), allow(dead_code))]
fn system_adapters() -> Vec<Adapter> {
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST,
        GetAdaptersAddresses, IP_ADAPTER_ADDRESSES_LH,
    };
    use windows_sys::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN};
    const ETHERNET: u32 = 6;
    const WIFI: u32 = 71;
    const UP: i32 = 1;
    // SAFETY: a NUL-terminated wide string of the system's, inside the buffer read below.
    unsafe fn words(at: *const u16) -> String {
        if at.is_null() {
            return String::new();
        }
        unsafe {
            let len = (0..).take_while(|i| *at.add(*i) != 0).count();
            String::from_utf16_lossy(std::slice::from_raw_parts(at, len))
        }
    }
    let flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
    let mut size = 32 * 1024u32;
    // 8-byte aligned, as the structures in it are.
    let mut buf: Vec<u64> = vec![];
    let mut got = false;
    for _ in 0..3 {
        buf.resize((size as usize).div_ceil(8), 0);
        // SAFETY: `buf` is `size` bytes long; the call writes the size it needs when it's short.
        let code = unsafe {
            GetAdaptersAddresses(
                AF_INET as u32,
                flags,
                std::ptr::null(),
                buf.as_mut_ptr().cast(),
                &mut size,
            )
        };
        match code {
            0 => {
                got = true;
                break;
            }
            // ERROR_BUFFER_OVERFLOW: again, with the size it asked for.
            111 => continue,
            _ => break,
        }
    }
    let mut out = vec![];
    if !got {
        return out;
    }
    let mut cur = buf.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
    // SAFETY: the call succeeded: a linked list within `buf`, ended by null.
    while let Some(a) = unsafe { cur.as_ref() } {
        cur = a.Next;
        if a.OperStatus != UP || !matches!(a.IfType, ETHERNET | WIFI) {
            continue;
        }
        let mac = (a.PhysicalAddressLength == 6)
            .then(|| {
                let [b0, b1, b2, b3, b4, b5, ..] = a.PhysicalAddress;
                Mac::new([b0, b1, b2, b3, b4, b5])
            })
            .flatten();
        let (name, described) = unsafe { (words(a.FriendlyName), words(a.Description)) };
        let mut unicast = a.FirstUnicastAddress;
        while let Some(u) = unsafe { unicast.as_ref() } {
            unicast = u.Next;
            let Some(addr) = (unsafe { u.Address.lpSockaddr.cast::<SOCKADDR_IN>().as_ref() })
            else {
                continue;
            };
            if addr.sin_family != AF_INET {
                continue;
            }
            // SAFETY: every bit pattern is an address.
            let ip = Ipv4Addr::from(u32::from_be(unsafe { addr.sin_addr.S_un.S_addr }));
            out.push(Adapter {
                physical: !crate::remote::is_virtual_or_tunnel(&described),
                name: name.clone(),
                mac,
                ip,
                prefix: u.OnLinkPrefixLength,
                wired: a.IfType == ETHERNET,
                described: described.clone(),
            });
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Whether it's set to be woken
// ---------------------------------------------------------------------------------------------

/// What a command of the system's prints, when it does within a few seconds.
#[cfg(any(target_os = "macos", windows))]
#[cfg_attr(any(test, feature = "test-support"), allow(dead_code))]
fn asked(program: &str, args: &[&str]) -> Option<String> {
    use std::io::Read;
    use std::process::Stdio;
    let mut child = trek_core::procs::command(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    let (tell, told) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut out = vec![];
        let read = stdout.read_to_end(&mut out).is_ok();
        let _ = tell.send(read.then_some(out));
    });
    let out = told.recv_timeout(Duration::from_secs(5)).ok().flatten();
    if out.is_none() {
        let _ = child.kill();
    }
    let done = child.wait().ok()?.success();
    Some(String::from_utf8_lossy(&out?).into_owned()).filter(|_| done)
}

/// Each line is asked of the person on that computer, said by another as "On Studio, …": it goes
/// over the wire, so in English.
type Setup = (WakeCan, Option<&'static str>);

/// What's said of a computer whose adapters are set up as `each`: one that wakes it is enough, or
/// that may and leaves nothing to turn on. Otherwise the first is what it's said of.
fn best(each: impl Iterator<Item = Setup>) -> Setup {
    each.min_by_key(|(can, turn_on)| match can {
        WakeCan::Yes | WakeCan::PluggedIn => 0,
        _ if turn_on.is_none() => 1,
        _ => 2,
    })
    .unwrap_or((WakeCan::Unsure, None))
}

const USE_A_CABLE: &str = "Use a network cable: on Wi-Fi it may not wake.";

#[cfg(any(test, feature = "test-support"))]
fn setup(_: &Adapter) -> Setup {
    (
        WakeCan::No,
        Some("Turn on Wake for network access in System Settings › Energy."),
    )
}

#[cfg(all(target_os = "macos", not(any(test, feature = "test-support"))))]
fn setup(adapter: &Adapter) -> Setup {
    mac_setup(
        &asked("/usr/bin/pmset", &["-g", "custom"]).unwrap_or_default(),
        adapter.wired,
    )
}

#[cfg(all(windows, not(any(test, feature = "test-support"))))]
fn setup(adapter: &Adapter) -> Setup {
    windows_setup(
        asked("powercfg", &["/devicequery", "wake_armed"]).as_deref(),
        &adapter.described,
        adapter.wired,
    )
}

#[cfg(all(
    unix,
    not(target_os = "macos"),
    not(any(test, feature = "test-support"))
))]
fn setup(adapter: &Adapter) -> Setup {
    let wakeup = std::path::Path::new("/sys/class/net")
        .join(&adapter.name)
        .join("device/power/wakeup");
    linux_setup(
        std::fs::read_to_string(wakeup).ok().as_deref(),
        adapter.wired,
    )
}

/// `pmset -g custom`: `womp` ("wake on magic packet") for mains power, and for the battery of a
/// Mac that has one.
#[cfg_attr(
    any(not(target_os = "macos"), feature = "test-support"),
    allow(dead_code)
)]
fn mac_setup(pmset: &str, wired: bool) -> Setup {
    let (mut mains, mut battery, mut laptop, mut on_battery) = (None, None, false, false);
    for line in pmset.lines() {
        match line.trim() {
            "Battery Power:" => (laptop, on_battery) = (true, true),
            "AC Power:" => on_battery = false,
            line => {
                if let Some(value) = line.strip_prefix("womp ") {
                    let on = Some(value.trim() == "1");
                    match on_battery {
                        true => battery = on,
                        false => mains = on,
                    }
                }
            }
        }
    }
    match (mains, wired) {
        (None, _) => (WakeCan::Unsure, None),
        (Some(false), _) if laptop => (
            WakeCan::No,
            Some("Turn on Wake for network access in System Settings › Battery › Options."),
        ),
        (Some(false), _) => (
            WakeCan::No,
            Some("Turn on Wake for network access in System Settings › Energy."),
        ),
        (Some(true), false) => (WakeCan::Unsure, Some(USE_A_CABLE)),
        (Some(true), true) if laptop && battery != Some(true) => (
            WakeCan::PluggedIn,
            Some("Keep it plugged in: on battery it doesn't wake."),
        ),
        (Some(true), true) => (WakeCan::Yes, None),
    }
}

/// `powercfg /devicequery wake_armed`: the devices allowed to wake a PC with S3 sleep, a line each.
#[cfg_attr(any(not(windows), feature = "test-support"), allow(dead_code))]
fn windows_setup(armed: Option<&str>, adapter: &str, wired: bool) -> Setup {
    let Some(armed) = armed.filter(|_| !adapter.is_empty()) else {
        return (WakeCan::Unsure, None);
    };
    // A second adapter of the same name is listed as "… (001)", and letters outside the console's
    // own set don't come through.
    let is_armed = armed.lines().any(|l| {
        (l.trim().strip_prefix(adapter))
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(" ("))
    });
    if !is_armed && (!adapter.is_ascii() || armed.contains('\u{FFFD}')) {
        return (WakeCan::Unsure, None);
    }
    match (is_armed, wired) {
        (false, _) => (
            WakeCan::No,
            Some(
                "Allow its network adapter to wake the PC in Device Manager, and turn on Wake on LAN in its firmware.",
            ),
        ),
        (true, false) => (WakeCan::Unsure, Some(USE_A_CABLE)),
        (true, true) => (WakeCan::Yes, None),
    }
}

/// `device/power/wakeup` of the interface. On, it's still not sure: the driver's own Wake-on-LAN
/// setting takes an administrator to read.
#[cfg_attr(
    any(windows, target_os = "macos", feature = "test-support"),
    allow(dead_code)
)]
fn linux_setup(wakeup: Option<&str>, wired: bool) -> Setup {
    match (wakeup.map(str::trim), wired) {
        (Some("disabled"), _) => (
            WakeCan::No,
            Some("Turn on Wake-on-LAN for its network adapter (ethtool -s <adapter> wol g)."),
        ),
        (_, false) => (WakeCan::Unsure, Some(USE_A_CABLE)),
        _ => (WakeCan::Unsure, None),
    }
}

// ---------------------------------------------------------------------------------------------
// Awake again
// ---------------------------------------------------------------------------------------------

/// Notices that the computer slept, asked every moment while it's awake. A Mac the network woke may
/// never say it woke (its screen stays off), nor may a PC with Modern Standby.
///
/// macOS and Linux count how long they've been asleep since they started, so a sleep of a second is
/// seen, and a clock that's set isn't taken for one. On Windows `Instant` counts sleep too, and the
/// clock that doesn't (`QueryUnbiasedInterruptTime`) goes on through much of a Modern Standby. But
/// nothing asks while Windows has desktop apps stopped, in either kind of sleep: there a long time
/// since last asked is the sleep. A standby through which Trek went on running is none.
#[derive(Debug, Default)]
pub struct Naps(Option<Seen>);

#[derive(Debug, Clone, Copy)]
struct Seen {
    at: Instant,
    /// How long the system has slept since it started (`None`: it doesn't say).
    asleep: Option<Duration>,
}

/// Where only the time since last asked tells: a shorter sleep than this isn't noticed.
const NAP: Duration = Duration::from_secs(20);

/// Where the system counts its sleep: less than this is the two clocks not read at once.
const BLINK: Duration = Duration::from_millis(100);

/// `Instant` goes on while the computer sleeps.
pub const INSTANT_COUNTS_SLEEP: bool = cfg!(windows);

/// How long this computer has slept since it started.
#[cfg(unix)]
fn asleep_so_far() -> Option<Duration> {
    #[cfg(target_os = "macos")]
    const CLOCKS: (libc::clockid_t, libc::clockid_t) =
        (libc::CLOCK_MONOTONIC_RAW, libc::CLOCK_UPTIME_RAW);
    #[cfg(not(target_os = "macos"))]
    const CLOCKS: (libc::clockid_t, libc::clockid_t) =
        (libc::CLOCK_BOOTTIME, libc::CLOCK_MONOTONIC);
    let read = |clock| {
        let mut t = libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        // SAFETY: `t` is a timespec the call fills.
        let ok = unsafe { libc::clock_gettime(clock, &mut t) } == 0;
        ok.then(|| Duration::new(t.tv_sec as u64, t.tv_nsec as u32))
    };
    // Again when something came between the reads (a busy computer, the sleep itself).
    for _ in 0..5 {
        let (before, all, after) = (read(CLOCKS.1)?, read(CLOCKS.0)?, read(CLOCKS.1)?);
        if after.saturating_sub(before) < BLINK / 4 {
            return Some(all.saturating_sub(before));
        }
    }
    None
}

#[cfg(not(unix))]
fn asleep_so_far() -> Option<Duration> {
    None
}

impl Naps {
    /// Whether it slept since last asked.
    pub fn slept(&mut self) -> bool {
        let asleep = asleep_so_far();
        if asleep.is_none() && !INSTANT_COUNTS_SLEEP {
            // It couldn't be told: next time.
            return false;
        }
        self.slept_by(Instant::now(), asleep)
    }

    /// Last asked before a sleep of `gap` that ends now.
    #[cfg(test)]
    pub fn stopped_for(gap: Duration) -> Self {
        let now = Instant::now();
        Self(Some(match INSTANT_COUNTS_SLEEP {
            true => Seen {
                at: now.checked_sub(gap).expect("up for longer than that"),
                asleep: None,
            },
            false => Seen {
                at: now,
                asleep: asleep_so_far().and_then(|all| all.checked_sub(gap)),
            },
        }))
    }

    fn slept_by(&mut self, at: Instant, asleep: Option<Duration>) -> bool {
        let before = self.0.replace(Seen { at, asleep });
        before.is_some_and(|before| match (before.asleep, asleep) {
            (Some(before), Some(now)) => now.saturating_sub(before) > BLINK,
            _ => at.duration_since(before.at) > NAP,
        })
    }
}

/// Whether a Mac is awake for somebody at it, and not in the half-wake a packet or its own upkeep
/// brings, with the screen off (`IOPMrootDomain`'s "System Capabilities" lack its graphics then).
/// `None`: it can't be told, or it's no Mac.
#[cfg(all(target_os = "macos", not(any(test, feature = "test-support"))))]
pub fn wide_awake() -> Option<bool> {
    use objc2::rc::Retained;
    use objc2_foundation::NSString;
    use std::ffi::{c_char, c_void};
    #[link(name = "IOKit", kind = "framework")]
    unsafe extern "C" {
        fn IOServiceMatching(name: *const c_char) -> *const c_void;
        fn IOServiceGetMatchingService(port: u32, matching: *const c_void) -> u32;
        fn IORegistryEntryCreateCFProperty(
            entry: u32,
            key: *const c_void,
            allocator: *const c_void,
            options: u32,
        ) -> *const c_void;
        fn IOObjectRelease(object: u32) -> i32;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFGetTypeID(cf: *const c_void) -> usize;
        fn CFNumberGetTypeID() -> usize;
        fn CFNumberGetValue(number: *const c_void, kind: isize, value: *mut c_void) -> u8;
        fn CFRelease(cf: *const c_void);
    }
    const GRAPHICS: i64 = 2;
    const SINT64: isize = 4;
    let key = NSString::from_str("System Capabilities");
    // SAFETY: the matching dictionary is consumed by the call that takes it; the service and the
    // property are ours to release, and the property is read only as the number it says it is.
    unsafe {
        let root = IOServiceGetMatchingService(0, IOServiceMatching(c"IOPMrootDomain".as_ptr()));
        if root == 0 {
            return None;
        }
        let said = IORegistryEntryCreateCFProperty(
            root,
            Retained::as_ptr(&key).cast(),
            std::ptr::null(),
            0,
        );
        IOObjectRelease(root);
        if said.is_null() {
            return None;
        }
        let mut can = 0i64;
        let read = CFGetTypeID(said) == CFNumberGetTypeID()
            && CFNumberGetValue(said, SINT64, (&raw mut can).cast()) != 0;
        CFRelease(said);
        read.then_some(can & GRAPHICS != 0)
    }
}

#[cfg(not(all(target_os = "macos", not(any(test, feature = "test-support")))))]
pub fn wide_awake() -> Option<bool> {
    None
}

/// Keeps a Mac the network woke from going back to sleep, while held: macOS's own assertion for a
/// computer serving another over the network, which on mains power holds a wake with the screen off
/// too. On battery it only holds off idle sleep.
#[cfg(target_os = "macos")]
pub struct Serving(u32);

#[cfg(target_os = "macos")]
impl Serving {
    pub fn start() -> Option<Self> {
        use objc2::rc::Retained;
        use objc2_foundation::NSString;
        use std::ffi::c_void;
        #[link(name = "IOKit", kind = "framework")]
        unsafe extern "C" {
            fn IOPMAssertionCreateWithName(
                kind: *const c_void,
                level: u32,
                name: *const c_void,
                id: *mut u32,
            ) -> i32;
        }
        const ON: u32 = 255;
        let kind = NSString::from_str("NetworkClientActive");
        let name = NSString::from_str("Another of your computers is using Trek here");
        let mut id = 0;
        // SAFETY: NSString is toll-free bridged to the CFString asked for; both outlive the call.
        let code = unsafe {
            IOPMAssertionCreateWithName(
                Retained::as_ptr(&kind).cast(),
                ON,
                Retained::as_ptr(&name).cast(),
                &mut id,
            )
        };
        (code == 0).then_some(Self(id))
    }
}

#[cfg(target_os = "macos")]
impl Drop for Serving {
    fn drop(&mut self) {
        #[link(name = "IOKit", kind = "framework")]
        unsafe extern "C" {
            fn IOPMAssertionRelease(id: u32) -> i32;
        }
        // SAFETY: an id the system gave, released once.
        unsafe { IOPMAssertionRelease(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_adapter_that_wakes_it_is_enough() {
        let armed = "Intel(R) Ethernet Connection I219-V\r\n";
        let of = |nic| windows_setup(Some(armed), nic, true);
        let (off, on) = (of("Realtek PCIe GbE"), of(armed.trim()));
        assert_eq!(off.0, WakeCan::No);
        for each in [[off, on], [on, off]] {
            assert_eq!(best(each.into_iter()), (WakeCan::Yes, None));
        }
        assert_eq!(best([off, off].into_iter()), off);
        assert_eq!(best([].into_iter()).0, WakeCan::Unsure);
        // On a cable already, it isn't told to use one.
        let wifi = windows_setup(Some("Wi-Fi 6 AX201"), "Wi-Fi 6 AX201", false);
        assert_eq!(best([off, wifi].into_iter()), off);
        let linux = linux_setup(Some("enabled"), true);
        assert_eq!(best([off, linux].into_iter()), linux);
    }

    #[test]
    fn a_macs_setting_for_mains_and_battery() {
        let desktop = "AC Power:\n sleep 1\n womp                 1\n";
        assert_eq!(mac_setup(desktop, true), (WakeCan::Yes, None));
        assert_eq!(mac_setup(desktop, false).0, WakeCan::Unsure, "Wi-Fi");
        let off = mac_setup("AC Power:\n womp 0\n", true);
        assert_eq!(off.0, WakeCan::No);
        assert!(off.1.unwrap().ends_with("› Energy."));
        let laptop = "Battery Power:\n womp 0\nAC Power:\n womp 1\n";
        assert_eq!(mac_setup(laptop, true).0, WakeCan::PluggedIn);
        let off = mac_setup("Battery Power:\n womp 0\nAC Power:\n womp 0\n", false);
        assert!(off.1.unwrap().ends_with("› Battery › Options."), "first");
        assert_eq!(mac_setup("", true), (WakeCan::Unsure, None));
    }

    #[test]
    fn a_pcs_adapter_is_armed_or_not() {
        let nic = "Realtek PCIe GbE Family Controller";
        let armed = format!("HID Keyboard Device\r\n{nic}\r\n\r\n");
        assert_eq!(windows_setup(Some(&armed), nic, true).0, WakeCan::Yes);
        assert_eq!(windows_setup(Some(&armed), nic, false).0, WakeCan::Unsure);
        assert_eq!(windows_setup(Some("NONE\r\n"), nic, true).0, WakeCan::No);
        assert_eq!(
            windows_setup(Some(&armed), "Realtek PCIe GbE", true).0,
            WakeCan::No,
            "a part of another's name isn't it"
        );
        assert_eq!(windows_setup(None, nic, true), (WakeCan::Unsure, None));
        let second = format!("{nic} (001)\r\n");
        assert_eq!(windows_setup(Some(&second), nic, true).0, WakeCan::Yes);
        assert_eq!(
            windows_setup(Some("R\u{FFFD}seau\r\n"), "Réseau", true).0,
            WakeCan::Unsure,
            "the console lost its letters"
        );
    }

    #[test]
    fn linux_is_unsure_at_best() {
        assert_eq!(linux_setup(Some("disabled\n"), true).0, WakeCan::No);
        assert_eq!(linux_setup(Some("enabled\n"), true).0, WakeCan::Unsure);
        assert_eq!(linux_setup(None, true), (WakeCan::Unsure, None));
    }

    #[test]
    fn a_macs_ports_say_wifi_and_their_own_address() {
        let ports = "\nHardware Port: Ethernet\nDevice: en0\nEthernet Address: a4:83:e7:00:11:22\n\nHardware Port: Wi-Fi\nDevice: en1\nEthernet Address: a4:83:e7:00:11:23\n\nHardware Port: Tunnel\nDevice: en5\nEthernet Address: N/A\n\nVLAN Configurations\n===================\n";
        let port = |device: &str, wifi, mac: Option<&str>| Port {
            device: device.into(),
            wifi,
            mac: mac.and_then(Mac::parse),
        };
        assert_eq!(
            hardware_ports(ports),
            [
                port("en0", false, Some("a4:83:e7:00:11:22")),
                port("en1", true, Some("a4:83:e7:00:11:23")),
                port("en5", false, None),
            ]
        );
        assert_eq!(
            Mac::parse("02:00:00:00:00:00"),
            None,
            "what macOS says in place of an address it hides"
        );
    }

    #[test]
    fn a_nap_of_any_length_is_seen_where_the_system_counts_them() {
        let up = Instant::now();
        let ms = Duration::from_millis;
        let mut naps = Naps::default();
        let mut slept = |at, asleep| naps.slept_by(up + ms(at), Some(ms(asleep)));
        assert!(!slept(0, 5_000), "nothing to compare with");
        assert!(
            !slept(60_000, 5_000),
            "awake for a minute between two looks"
        );
        assert!(slept(60_250, 9_000), "four seconds");
        assert!(!slept(60_500, 9_000), "said once");
        assert!(slept(60_750, 10_000), "one");
        assert!(!slept(61_000, 10_020), "the clocks read a moment apart");
    }

    #[cfg(unix)]
    #[test]
    fn this_computer_says_how_long_it_slept() {
        let before = asleep_so_far().expect("a count");
        let mut naps = Naps::default();
        assert!(!naps.slept());
        std::thread::sleep(Duration::from_millis(300));
        assert!(!naps.slept(), "a thread asleep isn't the computer");
        assert!(asleep_so_far().unwrap().saturating_sub(before) < BLINK);
    }

    #[test]
    fn on_windows_a_nap_is_a_long_time_since_last_asked() {
        let up = Instant::now();
        let secs = Duration::from_secs;
        let mut naps = Naps::default();
        let mut slept = |at| naps.slept_by(up + secs(at), None);
        assert!(!slept(0), "nothing to compare with");
        assert!(!slept(1), "awake");
        assert!(slept(140), "a short standby");
        assert!(!slept(141), "said once");
    }

    /// The real system's answer, on whatever runs this: every adapter it lists reads whole.
    #[test]
    fn this_computers_adapters_read() {
        for a in system_adapters() {
            assert!(a.prefix <= 32, "{a:?}");
            assert!(!a.name.is_empty(), "{a:?}");
        }
    }
}
