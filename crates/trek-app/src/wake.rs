//! What waking a computer over the network needs of this computer's system
//! (docs/MULTI-MACHINE.md, "Waking a computer"): its adapters, whether it's set to be woken (read,
//! never changed), sending the packet, and staying awake once the network woke it.

use std::net::Ipv4Addr;
use std::time::{Duration, Instant, SystemTime};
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
    // A cable first: it's what the setup is said of.
    mine.sort_by_key(|a| !a.wired);
    let (can, turn_on) = match mine.first() {
        Some(first) => setup(first),
        None => (WakeCan::Unsure, None),
    };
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
pub async fn send(adapters: Vec<tr::WakeAdapter>) -> Result<(), String> {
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
    sending.await.unwrap_or_else(|e| Err(e.to_string()))
}

fn why(e: &std::io::Error) -> String {
    use std::io::ErrorKind::{AddrNotAvailable, HostUnreachable, PermissionDenied};
    match e.kind() {
        AddrNotAvailable => "not on its network now".into(),
        // What macOS answers while Local Network is off for Trek.
        HostUnreachable | PermissionDenied if cfg!(target_os = "macos") => {
            "macOS didn't let Trek send. Allow Trek in System Settings › Privacy & Security › Local Network".into()
        }
        _ => format!("it couldn't be sent ({e})"),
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

/// Each line is asked of the person on that computer, said by another as "On Studio, …".
type Setup = (WakeCan, Option<&'static str>);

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
    use windows_sys::Win32::System::Power::{GetPwrCapabilities, SYSTEM_POWER_CAPABILITIES};
    // SAFETY: plain flags and numbers, for which zero is a value.
    let mut power: SYSTEM_POWER_CAPABILITIES = unsafe { std::mem::zeroed() };
    // SAFETY: the call fills the structure it's given.
    if unsafe { GetPwrCapabilities(&mut power) } && power.AoAc {
        return modern_standby_setup(adapter.wired, power.SystemBatteriesPresent);
    }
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

/// A PC with Modern Standby (S0 low power idle) in place of S3 sleep. Its network adapter may not be
/// among the devices `powercfg` lists as allowed to wake it, nor have a box to tick in Device
/// Manager, and a packet may wake it all the same: on a cable and mains power, as Microsoft has it
/// for its own PCs. Nothing says for sure.
#[cfg_attr(any(not(windows), feature = "test-support"), allow(dead_code))]
fn modern_standby_setup(wired: bool, battery: bool) -> Setup {
    let line = match (wired, battery) {
        (false, _) => Some(USE_A_CABLE),
        (true, true) => Some("Keep it plugged in: on battery it may not wake."),
        (true, false) => None,
    };
    (WakeCan::Unsure, line)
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
/// On macOS and Linux `Instant` stands still in sleep, so the clock on the wall gets ahead of it.
/// On Windows it counts sleep too, and the clock that doesn't (`QueryUnbiasedInterruptTime`) goes on
/// through much of a Modern Standby. But nothing asks while Windows has desktop apps stopped, in
/// either kind of sleep: there a long time since last asked is the sleep. A standby through which
/// Trek went on running is none.
#[derive(Debug, Default)]
pub struct Naps(Option<(SystemTime, Instant)>);

/// A shorter sleep than this isn't noticed.
const NAP: Duration = Duration::from_secs(20);

/// `Instant` goes on while the computer sleeps.
pub const INSTANT_COUNTS_SLEEP: bool = cfg!(windows);

impl Naps {
    /// Whether it slept since last asked.
    pub fn slept(&mut self) -> bool {
        self.slept_by(SystemTime::now(), Instant::now(), INSTANT_COUNTS_SLEEP)
    }

    /// Last asked before a sleep of `gap` that ends now.
    #[cfg(test)]
    pub fn stopped_for(gap: Duration) -> Self {
        let up = Instant::now();
        let up = match INSTANT_COUNTS_SLEEP {
            true => up.checked_sub(gap).expect("up for longer than that"),
            false => up,
        };
        Self(Some((SystemTime::now() - gap, up)))
    }

    /// `counts_sleep`: as `INSTANT_COUNTS_SLEEP`.
    fn slept_by(&mut self, wall: SystemTime, up: Instant, counts_sleep: bool) -> bool {
        let before = self.0.replace((wall, up));
        before.is_some_and(|(wall0, up0)| {
            let up = up.duration_since(up0);
            let asleep = match counts_sleep {
                true => up,
                false => (wall.duration_since(wall0).unwrap_or_default()).saturating_sub(up),
            };
            asleep > NAP
        })
    }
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
    fn a_pc_with_modern_standby_is_unsure_and_isnt_sent_to_device_manager() {
        let (can, line) = modern_standby_setup(true, true);
        assert_eq!(can, WakeCan::Unsure);
        assert!(line.unwrap().starts_with("Keep it plugged in"));
        let wifi = modern_standby_setup(false, true);
        assert_eq!(wifi, (WakeCan::Unsure, Some(USE_A_CABLE)));
        let desktop = modern_standby_setup(true, false);
        assert_eq!(desktop, (WakeCan::Unsure, None), "always plugged in");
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
    fn a_nap_is_the_wall_clock_getting_ahead() {
        let (wall, up) = (SystemTime::now(), Instant::now());
        let secs = Duration::from_secs;
        let mut naps = Naps::default();
        let mut slept = |w, u| naps.slept_by(wall + secs(w), up + secs(u), false);
        assert!(!slept(0, 0), "nothing to compare with");
        assert!(!slept(60, 60), "awake");
        assert!(slept(3660, 61));
        assert!(!slept(3661, 62), "said once");
        assert!(!slept(0, 63), "a clock set back");
    }

    #[test]
    fn on_windows_a_nap_is_a_long_time_since_last_asked() {
        let (wall, up) = (SystemTime::now(), Instant::now());
        let secs = Duration::from_secs;
        let mut naps = Naps::default();
        // `up` counts the sleep, as Windows' does: the two clocks never part.
        let mut slept = |w, u| naps.slept_by(wall + secs(w), up + secs(u), true);
        assert!(!slept(0, 0), "nothing to compare with");
        assert!(!slept(1, 1), "awake");
        assert!(slept(140, 140), "a short standby");
        assert!(!slept(141, 141), "said once");
        assert!(!slept(9000, 142), "a clock set forward");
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
