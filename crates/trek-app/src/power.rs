//! This computer's power (docs/MULTI-MACHINE.md, "Asleep, or paused"): whether it's plugged in, and
//! whether Windows pauses Trek while it sleeps. And Settings › Phone & Machines, "Stay reachable
//! while plugged in", which holds its sleep off.

use crate::workspace::Workspace;
use gpui_kit::*;
use std::time::{Duration, Instant};

/// How often the power is looked at while devices can connect: how long an unplugged computer goes
/// on being held awake.
const EVERY: Duration = Duration::from_secs(5);

/// What the system lists for its sleep being held off.
const REASON: &str = "Your phone and computers can reach Trek";

/// How long until a system that wouldn't hold its sleep off is asked again.
const ASK_AGAIN: Duration = Duration::from_secs(3 * 60);

/// This computer's sleep held off for its paired devices, let go when dropped.
pub struct Staying {
    /// None until the system has said yes.
    _held: Option<ActivityGuard>,
    _asking: Task<()>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Power {
    pub plugged_in: bool,
    /// Modern Standby: asleep, the network may stay up, but Windows pauses apps until somebody is
    /// at the computer. On battery always, plugged in soon after somebody picks Sleep.
    pub pauses: bool,
}

impl Power {
    /// Asks the system: off the main thread.
    pub fn read() -> Self {
        Self {
            plugged_in: plugged_in(),
            pauses: pauses(),
        }
    }

    /// What the paired devices are told, which only one that pauses needs to.
    pub fn told(self) -> Option<trek_remote::Power> {
        self.pauses.then_some(trek_remote::Power {
            pauses: true,
            on_battery: !self.plugged_in,
        })
    }
}

impl Workspace {
    /// Whether this computer is to be held awake for its paired devices.
    pub fn stays_reachable(&self) -> bool {
        self.settings.mobile.stay_reachable
            && self.remote.is_some()
            && self.power.is_some_and(|p| p.plugged_in)
    }

    /// Hold the sleep off, or let go. `again`: ask anew though it's held.
    pub fn keep_reachable(&mut self, again: bool, cx: &mut Context<Self>) {
        let stays = self.stays_reachable();
        if stays != self.staying.is_some() {
            tracing::info!("stay reachable: {stays}");
        }
        if !stays {
            (self.staying, self.stay_refused) = (None, None);
            return;
        }
        let now = cx.background_executor().now();
        let refused = |at: Instant| now.saturating_duration_since(at) >= ASK_AGAIN;
        if self.staying.is_some() && !again && !self.stay_refused.is_some_and(refused) {
            return;
        }
        // An answer can take longer than the next look is away.
        self.stay_refused = self.stay_refused.map(|_| now);
        let asked = cx.prevent_idle_sleep(REASON);
        // The last is held until the new one is.
        let last = self.staying.take().and_then(|s| s._held);
        let asking = cx.spawn(async move |ws, cx| {
            let said = asked.await;
            let _ = ws.update(cx, |ws, cx| ws.stay_answered(said, cx));
        });
        self.staying = Some(Staying {
            _held: last,
            _asking: asking,
        });
    }

    /// The system holds its sleep off, or won't (Linux without a desktop portal that does, say).
    fn stay_answered(&mut self, said: anyhow::Result<ActivityGuard>, cx: &mut Context<Self>) {
        let Some(staying) = &mut self.staying else {
            return;
        };
        let was = self.stay_refused;
        self.stay_refused = match said {
            Ok(held) => {
                staying._held = Some(held);
                None
            }
            Err(e) => {
                staying._held = None;
                if was.is_none() {
                    tracing::warn!("stay reachable: the system won't: {e:#}");
                }
                Some(cx.background_executor().now())
            }
        };
        if was.is_some() != self.stay_refused.is_some() {
            cx.notify();
        }
    }

    /// The system is going to sleep: the devices connected hear it while they still can.
    pub fn system_sleeps(&mut self) {
        // Unplugged a moment ago, say: what `follow` read last may be old. A quick call.
        #[cfg(windows)]
        if self.power.is_some() {
            self.power = Some(Power::read());
        }
        self.asleep = true;
        self.say_it_sleeps();
        if let Some(remote) = self.remote.as_mut() {
            remote.wake.going_to_sleep(std::time::Instant::now());
        }
    }

    /// The system woke. What it was asked before may have ended with the sleep (Windows drops it
    /// when somebody picks Sleep), so it's asked anew.
    pub fn system_wakes(&mut self, cx: &mut Context<Self>) {
        self.asleep = false;
        self.keep_reachable(true, cx);
        self.system_woke(cx);
    }

    pub(crate) fn say_it_sleeps(&self) {
        if let Some(remote) = &self.remote {
            let power = self.power.and_then(Power::told);
            (remote.handle).push(trek_remote::HostEvent::GoingToSleep { power });
        }
    }

    pub fn power_is(&mut self, now: Power, cx: &mut Context<Self>) {
        if self.power != Some(now) {
            tracing::info!("power: {now:?}");
            self.power = Some(now);
            // Held awake through a sleep until it was unplugged: from here on that one pauses Trek.
            if self.asleep && !now.plugged_in {
                self.say_it_sleeps();
            }
            cx.notify();
        }
        self.keep_reachable(false, cx);
    }
}

/// Follow the power for as long as devices can connect.
pub fn follow(ws: WeakEntity<Workspace>, cx: &mut Context<Workspace>) -> Task<()> {
    cx.spawn(async move |_, cx: &mut AsyncApp| {
        loop {
            let now = cx
                .background_executor()
                .spawn(async { Power::read() })
                .await;
            if ws.update(cx, |ws, cx| ws.power_is(now, cx)).is_err() {
                break;
            }
            cx.background_executor().timer(EVERY).await;
        }
    })
}

#[cfg(target_os = "macos")]
fn plugged_in() -> bool {
    use std::ffi::c_void;
    #[link(name = "IOKit", kind = "framework")]
    unsafe extern "C" {
        fn IOPSCopyPowerSourcesInfo() -> *const c_void;
        fn IOPSGetProvidingPowerSourceType(snapshot: *const c_void) -> *const c_void;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFRelease(cf: *const c_void);
    }
    // SAFETY: the snapshot is ours to release; the type is a string of its own (a CFString is an
    // NSString), read before that.
    unsafe {
        let snapshot = IOPSCopyPowerSourcesInfo();
        if snapshot.is_null() {
            return false;
        }
        let kind = IOPSGetProvidingPowerSourceType(snapshot).cast::<objc2_foundation::NSString>();
        let ac = kind.as_ref().is_some_and(|k| k.to_string() == "AC Power");
        CFRelease(snapshot);
        ac
    }
}

#[cfg(windows)]
fn plugged_in() -> bool {
    use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    const ONLINE: u8 = 1;
    const NO_BATTERY: u8 = 128;
    // SAFETY: plain numbers, which the call fills in.
    let mut s: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
    let read = unsafe { GetSystemPowerStatus(&mut s) } != 0;
    // 255 is "unknown", of a flag too.
    read && (s.ACLineStatus == ONLINE
        || (s.ACLineStatus != 0 && s.BatteryFlag != 255 && s.BatteryFlag & NO_BATTERY != 0))
}

#[cfg(target_os = "linux")]
fn plugged_in() -> bool {
    plugged_in_at(std::path::Path::new("/sys/class/power_supply"))
}

/// What the kernel lists of its power supplies: a charger that's on, or no battery of the computer's
/// own (a mouse's is a device's).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn plugged_in_at(supplies: &std::path::Path) -> bool {
    let mut battery = false;
    for supply in std::fs::read_dir(supplies).into_iter().flatten().flatten() {
        let read = |name: &str| {
            let said = std::fs::read_to_string(supply.path().join(name)).unwrap_or_default();
            said.trim().to_string()
        };
        if read("scope") == "Device" {
            continue;
        }
        match read("type").as_str() {
            "Battery" => battery = true,
            _ if read("online") == "1" => return true,
            _ => {}
        }
    }
    !battery
}

#[cfg(windows)]
pub fn pauses() -> bool {
    use windows_sys::Win32::System::Power::{GetPwrCapabilities, SYSTEM_POWER_CAPABILITIES};
    static PAUSES: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *PAUSES.get_or_init(|| {
        // SAFETY: plain numbers, which the call fills in.
        let mut can: SYSTEM_POWER_CAPABILITIES = unsafe { std::mem::zeroed() };
        unsafe { GetPwrCapabilities(&mut can) && can.AoAc }
    })
}

#[cfg(not(windows))]
pub fn pauses() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::plugged_in_at;

    #[test]
    fn a_linux_computer_knows_its_charger() {
        let dir = std::env::temp_dir().join(format!("trek-power-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let supply = |name: &str, files: &[(&str, &str)]| {
            let at = dir.join(name);
            std::fs::create_dir_all(&at).unwrap();
            for (file, says) in files {
                std::fs::write(at.join(file), format!("{says}\n")).unwrap();
            }
        };
        assert!(plugged_in_at(&dir), "no battery to run on");
        supply(
            "hidpp_battery_0",
            &[("type", "Battery"), ("scope", "Device")],
        );
        assert!(plugged_in_at(&dir), "a mouse's battery");
        supply("BAT0", &[("type", "Battery")]);
        supply("AC", &[("type", "Mains"), ("online", "0")]);
        assert!(!plugged_in_at(&dir));
        supply("ucsi-source-psy-1", &[("type", "USB"), ("online", "1")]);
        assert!(plugged_in_at(&dir), "charging over USB-C");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The machine this runs on answers, whichever it is.
    #[test]
    fn the_system_says() {
        let _ = super::Power::read();
    }
}
