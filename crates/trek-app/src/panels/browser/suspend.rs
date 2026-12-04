//! Which background tabs let their page go (Settings › Tools › Browser › Suspend idle tabs).
//!
//! A tab nobody has had in front for [`IDLE`], or under the system's memory pressure every
//! background tab but the [`KEEP_UNDER_PRESSURE`] seen last, is suspended: its address, title,
//! favicon, zoom and (macOS) Back/Forward list are kept as for a tab kept between launches
//! (`browser_tabs`), with a picture of the page, and its view goes with its web process. Shown
//! again (a click, an agent's `browser_switch`), it is made again as a kept tab is at launch, the
//! picture standing in until the page paints. On Windows the view stays and WebView2 suspends it
//! (`TrySuspend`): its renderer stops and gives memory back, and it wakes as it's shown.
//!
//! Some tabs are never suspended ([`Hold`]). The panel knows most of why; what only the page
//! knows (sound playing, text typed into a field) it asks the page ([`PROBE_JS`]) just before.
//! The choice itself is plain code ([`choose`]), tested without a view.

use std::time::{Duration, Instant};

/// How long a background tab goes without being in front before its page is let go.
pub const IDLE: Duration = Duration::from_secs(10 * 60);

/// Under memory pressure: the background tabs that stay, the ones in front most recently.
pub const KEEP_UNDER_PRESSURE: usize = 3;

/// How often the Browser looks for tabs gone idle.
pub const SWEEP_EVERY: Duration = Duration::from_secs(30);

/// Tabs being suspended at once (their page asked, their picture taken); the rest wait their
/// turn, so a sweep of many tabs doesn't hold many pictures at once or keep WebKit from
/// drawing any of them in time.
pub const AT_ONCE: usize = 4;

/// How long a page has to answer [`PROBE_JS`]: one that doesn't keeps its page this time.
pub const PROBE_WAIT: Duration = Duration::from_secs(2);

/// How long WebKit has to draw the picture kept of a page.
pub const SNAPSHOT_WAIT: Duration = Duration::from_secs(3);

/// The widest picture kept of a page, in pixels: one pixel to a point, so a page's picture is
/// tens of kilobytes, not megabytes.
pub const SNAPSHOT_MAX_WIDTH: u32 = 1600;

/// Why a tab keeps its page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hold {
    /// It's the tab in front.
    Front,
    /// The user marked it "Keep awake".
    KeepAwake,
    /// An agent is driving the Browser, or opened this page and the user hasn't seen it yet.
    Agent,
    /// A download it started is under way.
    Download,
    /// Its page waits on the user: a dialog, a permission, a passkey or Touch ID.
    Asking,
    /// A page it opened is still open (`window.opener`), or it is such a page or a sheet over one.
    Popup,
    /// Its page isn't one a tab keeps (Trek's own pages, `file:`, `about:`): it would come back
    /// as something else.
    NotKept,
    /// It plays sound or video, or uses the camera or microphone.
    Media,
    /// A field on it holds text the user typed.
    Typed,
}

/// A tab as the choice sees it: when it was last in front, and why it can't go, if it can't.
#[derive(Debug, Clone, Copy)]
pub struct TabNow {
    pub id: u64,
    pub seen: Instant,
    pub hold: Option<Hold>,
}

/// The tabs to suspend now, in the strip's order: every background tab without a hold that has
/// been out of the front for [`IDLE`], and under `pressure` every one but the
/// [`KEEP_UNDER_PRESSURE`] most recently in front (held tabs count among those few, so a held
/// tab doesn't push another out). The page still gets its say ([`PROBE_JS`]) before it goes.
pub fn choose(tabs: &[TabNow], now: Instant, pressure: bool) -> Vec<u64> {
    let mut recent: Vec<&TabNow> = tabs
        .iter()
        .filter(|t| t.hold != Some(Hold::Front))
        .collect();
    recent.sort_by(|a, b| b.seen.cmp(&a.seen));
    let kept_for_pressure: Vec<u64> = recent
        .iter()
        .take(KEEP_UNDER_PRESSURE)
        .map(|t| t.id)
        .collect();
    tabs.iter()
        .filter(|t| t.hold.is_none())
        .filter(|t| {
            let idle = now.saturating_duration_since(t.seen) >= IDLE;
            idle || pressure && !kept_for_pressure.contains(&t.id)
        })
        .map(|t| t.id)
        .collect()
}

/// Asks the page, just before it's suspended, what only it knows: whether sound or video plays
/// with its sound on (or in picture-in-picture or full screen), and whether a field the user
/// typed into still holds text (`INIT_JS` notes each field typed into, from the user's own key
/// presses only). Answers JSON in a string, as `agent_core::answer` reads a script's.
pub const PROBE_JS: &str = r#"(() => {
  let media = !!document.pictureInPictureElement || !!document.fullscreenElement;
  for (const m of document.querySelectorAll('video, audio')) {
    if (!m.paused && !m.ended && !m.muted && m.volume > 0) { media = true; break; }
  }
  let typed = false;
  const fields = window.__trekTyped;
  if (fields) for (const el of Array.from(fields)) {
    if (!el.isConnected) { fields.delete(el); continue; }
    const text = el.isContentEditable ? el.textContent : el.value;
    if (typeof text === 'string' && text.trim() !== '') { typed = true; break; }
  }
  return JSON.stringify({ media, typed });
})()"#;

/// What the page answered [`PROBE_JS`] (`raw`, as the web view hands a script's value over):
/// `Some(None)` it can go, `Some(Some(hold))` it keeps its page, `None` no answer Trek can read
/// (a page that's busy or mid-load keeps its page this time).
pub fn probe_answer(raw: &str) -> Option<Option<Hold>> {
    let raw = raw.trim();
    let text = match serde_json::from_str::<serde_json::Value>(raw).ok()? {
        serde_json::Value::String(s) => s,
        other => other.to_string(),
    };
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    let flag = |k: &str| v.get(k).and_then(serde_json::Value::as_bool);
    let (media, typed) = (flag("media")?, flag("typed")?);
    Some(if media {
        Some(Hold::Media)
    } else if typed {
        Some(Hold::Typed)
    } else {
        None
    })
}

/// The size a page's picture is kept at: `(w, h)` pixels taken at `scale` pixels a point, made
/// one pixel a point and no wider than [`SNAPSHOT_MAX_WIDTH`], keeping its shape.
pub fn snapshot_size((w, h): (u32, u32), scale: f32) -> (u32, u32) {
    let scale = if scale.is_finite() && scale >= 1.0 {
        scale
    } else {
        1.0
    };
    let mut tw = (w as f32 / scale).round().max(1.0) as u32;
    let mut th = (h as f32 / scale).round().max(1.0) as u32;
    if tw > SNAPSHOT_MAX_WIDTH {
        th = ((th as u64 * SNAPSHOT_MAX_WIDTH as u64) / tw as u64).max(1) as u32;
        tw = SNAPSHOT_MAX_WIDTH;
    }
    (tw, th)
}

/// A page's picture as the tab keeps it: decoded (TIFF from WebKit, PNG elsewhere), brought to
/// one pixel a point of the `points` wide page ([`snapshot_size`]) and kept as a JPEG. Off the
/// main thread.
pub fn encode_snapshot(bytes: &[u8], points: f32) -> Option<Vec<u8>> {
    let picture = image::load_from_memory(bytes).ok()?;
    let scale = picture.width() as f32 / points;
    let (w, h) = snapshot_size((picture.width(), picture.height()), scale);
    let picture = if (w, h) == (picture.width(), picture.height()) {
        picture
    } else {
        picture.thumbnail_exact(w, h)
    };
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 70)
        .encode_image(&picture.into_rgb8())
        .ok()?;
    Some(out)
}

/// A kept picture made ready to draw (GPUI's pixels are BGRA). Off the main thread.
pub fn decode_snapshot(jpeg: &[u8]) -> Option<gpui_kit::RenderImage> {
    let mut pixels = image::load_from_memory(jpeg).ok()?.into_rgba8();
    for px in pixels.chunks_exact_mut(4) {
        px.swap(0, 2);
    }
    Some(gpui_kit::RenderImage::new(vec![image::Frame::new(pixels)]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(id: u64, idle_for: Duration, hold: Option<Hold>, now: Instant) -> TabNow {
        TabNow {
            id,
            seen: now - idle_for,
            hold,
        }
    }

    const MIN: Duration = Duration::from_secs(60);

    #[test]
    fn a_background_tab_goes_after_the_idle_window_and_not_before() {
        let now = Instant::now() + Duration::from_secs(3600);
        let tabs = [
            tab(1, 30 * MIN, Some(Hold::Front), now),
            tab(2, 9 * MIN, None, now),
            tab(3, 10 * MIN, None, now),
            tab(4, 45 * MIN, None, now),
        ];
        assert_eq!(choose(&tabs, now, false), vec![3, 4]);
    }

    #[test]
    fn a_held_tab_keeps_its_page_however_long_it_waits() {
        let now = Instant::now() + Duration::from_secs(7200);
        let holds = [
            Hold::Front,
            Hold::KeepAwake,
            Hold::Agent,
            Hold::Download,
            Hold::Asking,
            Hold::Popup,
            Hold::NotKept,
            Hold::Media,
            Hold::Typed,
        ];
        let tabs: Vec<TabNow> = holds
            .iter()
            .enumerate()
            .map(|(i, h)| tab(i as u64 + 1, 90 * MIN, Some(*h), now))
            .collect();
        assert!(choose(&tabs, now, false).is_empty());
        assert!(choose(&tabs, now, true).is_empty());
    }

    #[test]
    fn under_pressure_all_but_the_last_few_go_at_once() {
        let now = Instant::now() + Duration::from_secs(3600);
        // Tab 1 in front; 2–7 left the front a minute apart, 2 most recently.
        let mut tabs = vec![tab(1, Duration::ZERO, Some(Hold::Front), now)];
        for id in 2..=7 {
            tabs.push(tab(id, MIN * id as u32, None, now));
        }
        // No pressure: none has been idle long enough.
        assert!(choose(&tabs, now, false).is_empty());
        // Pressure: the three seen last stay (2, 3, 4), the rest go.
        assert_eq!(choose(&tabs, now, true), vec![5, 6, 7]);
    }

    #[test]
    fn a_held_tab_counts_among_the_few_kept_under_pressure() {
        let now = Instant::now() + Duration::from_secs(3600);
        let tabs = [
            tab(1, Duration::ZERO, Some(Hold::Front), now),
            tab(2, MIN, Some(Hold::Media), now),
            tab(3, 2 * MIN, None, now),
            tab(4, 3 * MIN, None, now),
            tab(5, 4 * MIN, None, now),
        ];
        // 2 (playing), 3 and 4 are the three seen last: only 5 goes, and 2 still plays.
        assert_eq!(choose(&tabs, now, true), vec![5]);
    }

    #[test]
    fn the_pages_answer_says_whether_it_can_go() {
        // As WebKit hands a script's string over: JSON of a JSON string.
        let free = serde_json::to_string(r#"{"media":false,"typed":false}"#).unwrap();
        assert_eq!(probe_answer(&free), Some(None));
        let playing = serde_json::to_string(r#"{"media":true,"typed":true}"#).unwrap();
        assert_eq!(probe_answer(&playing), Some(Some(Hold::Media)));
        assert_eq!(
            probe_answer(r#"{"media":false,"typed":true}"#),
            Some(Some(Hold::Typed))
        );
        // A page that didn't run it, or answered something else, keeps its page this time.
        for raw in ["", "null", "\"\"", "{\"media\":1}", "not json"] {
            assert_eq!(probe_answer(raw), None, "{raw:?}");
        }
    }

    #[test]
    fn a_pages_picture_is_kept_one_pixel_a_point_and_never_too_wide() {
        assert_eq!(snapshot_size((2400, 1600), 2.0), (1200, 800));
        assert_eq!(snapshot_size((1200, 800), 1.0), (1200, 800));
        assert_eq!(snapshot_size((6400, 2000), 2.0), (1600, 500));
        // A scale that makes no sense is taken as one.
        assert_eq!(snapshot_size((800, 600), 0.0), (800, 600));
        assert_eq!(snapshot_size((800, 600), f32::NAN), (800, 600));
    }

    #[test]
    fn a_pages_picture_survives_the_round_trip_smaller() {
        // A 2x "screenshot": the left half red, the right half blue.
        let (w, h) = (400u32, 200u32);
        let shot = image::RgbaImage::from_fn(w, h, |x, _| {
            if x < w / 2 {
                image::Rgba([220, 20, 20, 255])
            } else {
                image::Rgba([20, 20, 220, 255])
            }
        });
        let mut png = Vec::new();
        image::DynamicImage::ImageRgba8(shot)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let jpeg = encode_snapshot(&png, 200.0).expect("encoded");
        assert!(jpeg.len() < png.len().max(4096), "{} bytes", jpeg.len());
        let back = image::load_from_memory(&jpeg).unwrap().into_rgb8();
        assert_eq!(back.dimensions(), (200, 100));
        // Colours come through (JPEG is lossy: near enough).
        let left = back.get_pixel(20, 50);
        let right = back.get_pixel(180, 50);
        assert!(left[0] > 150 && left[2] < 90, "{left:?}");
        assert!(right[2] > 150 && right[0] < 90, "{right:?}");
        // Ready to draw: GPUI's BGRA, the same size.
        let drawn = decode_snapshot(&jpeg).expect("decoded");
        let bytes = drawn.as_bytes(0).unwrap();
        assert_eq!(bytes.len(), 200 * 100 * 4);
        assert!(
            bytes[2] > 150 && bytes[0] < 90,
            "BGRA red: {:?}",
            &bytes[..4]
        );
        assert!(encode_snapshot(b"not a picture", 200.0).is_none());
        // A page of no width: the picture is kept as it came.
        assert_eq!(
            image::load_from_memory(&encode_snapshot(&png, 0.0).unwrap())
                .unwrap()
                .width(),
            400
        );
    }
}
