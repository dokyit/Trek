//! `trek-mcp android` — Android phones and emulators through the Android SDK's `adb`
//! (`trek_core::android`): the Windows and Linux counterpart of `trek-mcp simulator`, and on a Mac
//! beside it.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use trek_core::android::{self as droid, Device, Sdk, State};

use crate::outline::{self, Checked, Frame, Ids, Node, Refs, View};
use crate::rpc::{
    self, ToolDef, ToolResult, arg_f64, arg_point, arg_str, opt_f64, opt_str, point_schema, text,
};
use crate::util::{MAX_IMAGE_SIDE, fmt_num};

const INSTRUCTIONS: &str = "Android phones and emulators. android_list finds devices and android_boot starts a \
virtual one. Read the screen with android_elements first: tappable elements carry refs (e12) for android_tap while \
they stay; read again after the screen changes, or android_wait. Take an android_screenshot when looks matter; x/y \
for android_tap and android_swipe are pixels in it. Every tool takes an optional device (default: the one running).";

const NO_SDK: &str = "There's no Android SDK on this computer. Install it in Trek ▸ Settings ▸ Tools ▸ Android \
(or install Android Studio), then try again.";

/// How often `android_wait` reads the screen again.
const WAIT_POLL: Duration = Duration::from_millis(600);

/// Screenshot pixel → device pixel, per device.
#[derive(Default)]
pub struct Android {
    factors: HashMap<String, f64>,
    refs: HashMap<String, Refs>,
    /// The user's messages end a wait.
    user: trek_ipc::UserWrote,
}

fn sdk() -> Result<Sdk, String> {
    droid::find_sdk().ok_or_else(|| NO_SDK.to_string())
}

fn err(e: impl std::fmt::Display) -> String {
    format!("{e:#}")
}

/// `[x1,y1][x2,y2]`, uiautomator's bounds, as a frame in device pixels.
fn bounds(s: &str) -> Option<Frame> {
    let nums: Vec<f64> = s
        .split(|c: char| !(c.is_ascii_digit() || c == '-'))
        .filter(|p| !p.is_empty())
        .filter_map(|p| p.parse().ok())
        .collect();
    let [x1, y1, x2, y2] = nums[..] else {
        return None;
    };
    Some(Frame {
        x: x1,
        y: y1,
        w: (x2 - x1).max(0.0),
        h: (y2 - y1).max(0.0),
    })
}

/// An Android view class in plain words, as a node's role.
fn role_of(class: &str, clickable: bool) -> String {
    let simple = class.rsplit('.').next().unwrap_or(class);
    let simple = simple.strip_prefix("AppCompat").unwrap_or(simple);
    let simple = simple.strip_prefix("Material").unwrap_or(simple);
    match simple {
        "Button" | "ImageButton" | "FloatingActionButton" | "ExtendedFloatingActionButton" => {
            "button".into()
        }
        "EditText" | "AutoCompleteTextView" | "TextInputEditText" | "SearchAutoComplete" => {
            "text field".into()
        }
        "TextView" | "CheckedTextView" if clickable => "button".into(),
        "TextView" => "text".into(),
        "CheckBox" => "checkbox".into(),
        "Switch" | "SwitchCompat" | "SwitchMaterial" | "ToggleButton" => "switch".into(),
        "RadioButton" => "radio button".into(),
        "ImageView" => "image".into(),
        "RecyclerView" | "ListView" | "GridView" => "list".into(),
        "ScrollView" | "HorizontalScrollView" | "NestedScrollView" => "scroll area".into(),
        "WebView" => "web view".into(),
        "SeekBar" | "Slider" => "slider".into(),
        "ProgressBar" => "progress indicator".into(),
        "Spinner" => "pop up button".into(),
        "TabWidget" | "TabLayout" => "tab group".into(),
        "Toolbar" => "toolbar".into(),
        "View" | "ViewGroup" | "FrameLayout" | "LinearLayout" | "RelativeLayout"
        | "ConstraintLayout" | "CoordinatorLayout" | "DrawerLayout" | "CardView" | "" => {
            if clickable {
                "button".into()
            } else {
                "group".into()
            }
        }
        other => outline::role_words(other),
    }
}

/// An attribute of one `<node …>` tag.
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let key = format!(" {name}=\"");
    let start = tag.find(&key)? + key.len();
    let end = tag[start..].find('"')? + start;
    Some(&tag[start..end])
}

fn unescape(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&#10;", "\n")
        .replace("&amp;", "&")
}

/// A screen as uiautomator writes it, as outline nodes numbered by where they sit, with each
/// one's resource id (what the app's developer named it: `login_button`).
pub fn parse_tree(xml: &str) -> Result<(Vec<Node>, Ids), String> {
    struct Open {
        node: Node,
        id: Option<String>,
    }
    let mut stack: Vec<Open> = Vec::new();
    let mut roots: Vec<Node> = Vec::new();
    let mut ids_by_node: Vec<(Vec<usize>, String)> = Vec::new();
    // Ids are found by place after numbering, so each node carries its id in a side list keyed
    // by a running counter, set once the tree is whole.
    let mut counter = 0usize;
    let mut id_of: HashMap<usize, String> = HashMap::new();
    let mut rest = xml;
    if !xml.contains("<hierarchy") {
        return Err("uiautomator didn't give a screen".into());
    }
    loop {
        let open = rest.find("<node ");
        let close = rest.find("</node>");
        match (open, close) {
            (Some(o), c) if c.is_none_or(|c| o < c) => {
                let after = &rest[o..];
                let Some(end) = after.find('>') else { break };
                let tag = &after[..end + 1];
                rest = &after[end + 1..];
                let flag = |k: &str| attribute(tag, k) == Some("true");
                let class = attribute(tag, "class").unwrap_or("");
                let text_attr = attribute(tag, "text").map(unescape).unwrap_or_default();
                let desc = attribute(tag, "content-desc")
                    .map(unescape)
                    .unwrap_or_default();
                let clickable = flag("clickable") || flag("long-clickable");
                let role = role_of(class, clickable);
                let field = role == "text field";
                let secure = flag("password");
                let checkable = flag("checkable");
                let (name, value) = if field {
                    let hint = attribute(tag, "hint").map(unescape).unwrap_or_default();
                    let name = if !desc.is_empty() { desc.clone() } else { hint };
                    (
                        name,
                        (!secure && !text_attr.is_empty()).then(|| text_attr.clone()),
                    )
                } else if !desc.is_empty() {
                    (desc.clone(), None)
                } else {
                    (text_attr.clone(), None)
                };
                let node = Node {
                    role,
                    name,
                    value,
                    secure,
                    disabled: attribute(tag, "enabled") == Some("false"),
                    focused: flag("focused"),
                    selected: flag("selected"),
                    checked: checkable.then(|| {
                        if flag("checked") {
                            Checked::Yes
                        } else {
                            Checked::No
                        }
                    }),
                    frame: attribute(tag, "bounds").and_then(bounds),
                    acts: clickable || checkable || field,
                    identity: Some(counter as u64),
                    ..Node::default()
                };
                if let Some(id) = attribute(tag, "resource-id").filter(|s| !s.is_empty()) {
                    let short = id.split(":id/").nth(1).unwrap_or(id);
                    id_of.insert(counter, short.to_string());
                }
                counter += 1;
                let open = Open { node, id: None };
                if tag.ends_with("/>") {
                    match stack.last_mut() {
                        Some(parent) => parent.node.children.push(open.node),
                        None => roots.push(open.node),
                    }
                } else {
                    stack.push(open);
                }
            }
            (_, Some(c)) => {
                rest = &rest[c + "</node>".len()..];
                if let Some(done) = stack.pop() {
                    let _ = done.id;
                    match stack.last_mut() {
                        Some(parent) => parent.node.children.push(done.node),
                        None => roots.push(done.node),
                    }
                }
            }
            _ => break,
        }
    }
    while let Some(done) = stack.pop() {
        match stack.last_mut() {
            Some(parent) => parent.node.children.push(done.node),
            None => roots.push(done.node),
        }
    }
    name_rows(&mut roots);
    outline::number(&mut roots);
    // Each node's identity is the counter it was read with: its id, by its place now.
    fn walk(nodes: &[Node], id_of: &HashMap<usize, String>, out: &mut Vec<(Vec<usize>, String)>) {
        for n in nodes {
            if let Some(id) = n.identity.and_then(|i| id_of.get(&(i as usize))) {
                out.push((n.place.clone(), id.clone()));
            }
            walk(&n.children, id_of, out);
        }
    }
    walk(&roots, &id_of, &mut ids_by_node);
    // Identities as read here aren't the same object's from one reading to the next: refs are
    // proven by what an element is, not by them.
    fn clear(nodes: &mut [Node]) {
        for n in nodes {
            n.identity = None;
            clear(&mut n.children);
        }
    }
    clear(&mut roots);
    let mut ids = Ids::default();
    for (place, id) in ids_by_node {
        ids.set(&place, &id);
    }
    Ok((roots, ids))
}

/// A row Android makes clickable as a whole (a settings entry, a list item) says nothing itself:
/// its words are in the text inside it. It's named by the first two, so a ref names what it
/// opens ("Network & internet · Mobile, Wi‑Fi, hotspot").
fn name_rows(nodes: &mut [Node]) {
    fn texts(n: &Node, out: &mut Vec<String>) {
        for c in &n.children {
            if out.len() >= 2 {
                return;
            }
            if c.role == "text" && !c.name.trim().is_empty() {
                out.push(c.name.trim().to_string());
            } else if !c.acts {
                texts(c, out);
            }
        }
    }
    for n in nodes {
        name_rows(&mut n.children);
        if n.acts && n.name.is_empty() && n.role != "text field" {
            let mut words = Vec::new();
            texts(n, &mut words);
            n.name = words.join(" · ");
        }
    }
}

/// The screen's size: the root's frame, which holds everything.
fn screen(roots: &[Node]) -> Option<Frame> {
    roots.iter().find_map(|n| n.frame)
}

/// Shrink an RGBA picture to `tw`×`th` by averaging each target pixel's area.
fn downscale(rgba: &[u8], w: usize, h: usize, tw: usize, th: usize) -> Vec<u8> {
    let mut out = vec![0u8; tw * th * 4];
    for ty in 0..th {
        let y0 = ty * h / th;
        let y1 = ((ty + 1) * h / th).max(y0 + 1).min(h);
        for tx in 0..tw {
            let x0 = tx * w / tw;
            let x1 = ((tx + 1) * w / tw).max(x0 + 1).min(w);
            let mut sum = [0u32; 4];
            for y in y0..y1 {
                for x in x0..x1 {
                    let i = (y * w + x) * 4;
                    for c in 0..4 {
                        sum[c] += rgba[i + c] as u32;
                    }
                }
            }
            let n = ((y1 - y0) * (x1 - x0)) as u32;
            let o = (ty * tw + tx) * 4;
            for c in 0..4 {
                out[o + c] = (sum[c] / n.max(1)) as u8;
            }
        }
    }
    out
}

/// A screenshot no longer than `MAX_IMAGE_SIDE`: (PNG, its width, height, device pixels per
/// screenshot pixel).
pub fn fit_png(png_bytes: &[u8]) -> Result<(Vec<u8>, u32, u32, f64), String> {
    let decoder = png::Decoder::new(std::io::Cursor::new(png_bytes));
    let mut reader = decoder
        .read_info()
        .map_err(|e| format!("The screenshot isn't a PNG: {e}"))?;
    let (w, h) = (reader.info().width, reader.info().height);
    let long = w.max(h);
    if long <= MAX_IMAGE_SIDE {
        return Ok((png_bytes.to_vec(), w, h, 1.0));
    }
    let mut buf = vec![
        0;
        reader
            .output_buffer_size()
            .ok_or("The screenshot is too large")?
    ];
    let frame = reader
        .next_frame(&mut buf)
        .map_err(|e| format!("Couldn't read the screenshot: {e}"))?;
    let data = &buf[..frame.buffer_size()];
    let rgba: Vec<u8> = match frame.color_type {
        png::ColorType::Rgba => data.to_vec(),
        png::ColorType::Rgb => data
            .chunks(3)
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        other => {
            return Err(format!(
                "The screenshot's colours are {other:?}, which Trek doesn't read"
            ));
        }
    };
    let factor = long as f64 / MAX_IMAGE_SIDE as f64;
    let (tw, th) = (
        ((w as f64 / factor).round() as u32).max(1),
        ((h as f64 / factor).round() as u32).max(1),
    );
    let small = downscale(&rgba, w as usize, h as usize, tw as usize, th as usize);
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, tw, th);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(&small).map_err(|e| e.to_string())?;
    }
    Ok((out, tw, th, w as f64 / tw as f64))
}

/// What a wait is for: text (in a name or value) or an element (role or name), to show or go.
struct Awaited<'a> {
    needle: &'a str,
    by_text: bool,
    gone: bool,
}

impl Awaited<'_> {
    fn what(&self) -> String {
        if self.by_text {
            format!("the text {:?}", self.needle)
        } else {
            format!("an element matching {:?}", self.needle)
        }
    }

    fn met(&self, roots: &[Node]) -> bool {
        let there = if self.by_text {
            outline::has_text(roots, self.needle)
        } else {
            outline::has_element(roots, self.needle)
        };
        there != self.gone
    }
}

impl Android {
    /// The tools of a session Trek started.
    pub fn from_env() -> Self {
        Self {
            user: trek_ipc::UserWrote::from_env(),
            ..Self::default()
        }
    }

    /// The device a call means: the one `device` names, else the one running (the first ready).
    fn resolve(&self, sdk: &Sdk, args: &Value) -> Result<Device, String> {
        let all = droid::devices(sdk).map_err(err)?;
        match opt_str(args, "device").map(str::trim).filter(|s| !s.is_empty()) {
            Some(want) => all.into_iter().find(|d| d.matches(want)).ok_or_else(|| {
                format!("No Android device or virtual device is called {want}. android_list shows them.")
            }),
            None => all
                .iter()
                .find(|d| d.state == State::Ready)
                .or_else(|| all.iter().find(|d| d.serial.is_some()))
                .cloned()
                .ok_or_else(|| {
                    "No Android device is running. android_list shows the virtual devices; android_boot starts one.".to_string()
                }),
        }
    }

    /// `resolve`, ready to drive: its serial.
    fn ready(&self, sdk: &Sdk, args: &Value) -> Result<(Device, String), String> {
        let d = self.resolve(sdk, args)?;
        match (&d.serial, d.state) {
            (Some(serial), State::Ready) => Ok((d.clone(), serial.clone())),
            (_, State::Off) => Err(format!("{} isn't running: android_boot starts it.", d.name)),
            (_, state) => Err(format!(
                "{} is {}; try again once it's ready.",
                d.name,
                state.words()
            )),
        }
    }

    fn factor(&self, serial: &str, roots: &[Node]) -> f64 {
        self.factors.get(serial).copied().unwrap_or_else(|| {
            screen(roots)
                .map(|s| (s.w.max(s.h) / MAX_IMAGE_SIDE as f64).max(1.0))
                .unwrap_or(1.0)
        })
    }

    fn to_device(&self, serial: &str, x: f64, y: f64) -> (f64, f64) {
        let f = self.factors.get(serial).copied().unwrap_or(1.0);
        (x * f, y * f)
    }

    fn list(&self) -> ToolResult {
        let sdk = sdk()?;
        let all = droid::devices(&sdk).map_err(err)?;
        if all.is_empty() {
            return Ok(vec![text(
                "No Android devices: no virtual device is made and no phone is connected (a phone needs USB debugging on, in its Developer options). Settings › Tools › Android in Trek makes a virtual device.",
            )]);
        }
        let lines: Vec<String> = all
            .iter()
            .map(|d| {
                json!({
                    "name": d.name,
                    "device": d.serial.clone().or_else(|| d.avd.clone()),
                    "kind": if d.is_emulator() { "emulator" } else { "phone" },
                    "state": d.state.words().as_str(),
                })
                .to_string()
            })
            .collect();
        Ok(vec![text(format!(
            "{} Android devices.\n{}",
            all.len(),
            lines.join("\n")
        ))])
    }

    fn boot(&self, args: &Value) -> ToolResult {
        let sdk = sdk()?;
        let want = arg_str(args, "device")?.trim().to_string();
        let all = droid::devices(&sdk).map_err(err)?;
        let d = all.iter().find(|d| d.matches(&want)).ok_or_else(|| {
            format!("No virtual device is called {want}. android_list shows them.")
        })?;
        let Some(avd) = d.avd.clone() else {
            return Err(format!(
                "{} is a phone: it's started on the phone itself.",
                d.name
            ));
        };
        if d.state == State::Ready {
            return Ok(vec![text(format!("{} is already running.", d.name))]);
        }
        if d.state == State::Off {
            let slow = droid::acceleration(&sdk).is_err();
            droid::boot(&sdk, &avd, slow).map_err(err)?;
        }
        let serial = droid::wait_ready(&sdk, &avd, Duration::from_secs(300)).map_err(err)?;
        Ok(vec![text(format!(
            "{} is running as {serial}. Trek's Android tool shows its screen; android_elements reads it.",
            d.name
        ))])
    }

    fn shutdown(&self, args: &Value) -> ToolResult {
        let sdk = sdk()?;
        let (d, serial) = self.ready(&sdk, args)?;
        if !d.is_emulator() {
            return Err(format!(
                "{} is a phone: Trek doesn't turn phones off.",
                d.name
            ));
        }
        droid::shutdown(&sdk, &serial).map_err(err)?;
        Ok(vec![text(format!("Shut down {}.", d.name))])
    }

    fn screenshot(&mut self, args: &Value) -> ToolResult {
        let sdk = sdk()?;
        let (d, serial) = self.ready(&sdk, args)?;
        let raw = droid::screencap(&sdk, &serial).map_err(err)?;
        let (png, w, h, factor) = fit_png(&raw)?;
        self.factors.insert(serial.clone(), factor);
        use base64::Engine as _;
        let b64 = base64::engine::general_purpose::STANDARD.encode(&png);
        let mapping = if (factor - 1.0).abs() < 0.01 {
            "Screenshot pixels are the device's pixels.".to_string()
        } else {
            format!(
                "1 screenshot px = {} device px; pass coordinates from this image and trek-mcp converts them.",
                fmt_num(factor)
            )
        };
        Ok(vec![
            rpc::image_png(b64),
            text(format!(
                "{} ({serial}) screenshot: {w}x{h} px. {mapping}",
                d.name
            )),
        ])
    }

    fn describe(sdk: &Sdk, serial: &str) -> Result<(Vec<Node>, Ids), String> {
        parse_tree(&droid::ui_dump(sdk, serial).map_err(err)?)
    }

    #[allow(clippy::too_many_arguments)]
    fn outlined(
        &mut self,
        d: &Device,
        serial: &str,
        roots: &[Node],
        ids: &Ids,
        filter: Option<&str>,
        interactive_only: bool,
        max: usize,
    ) -> String {
        let view = View {
            filter,
            interactive_only,
            max,
            scale: self.factor(serial, roots),
            origin: (0.0, 0.0),
            shows: screen(roots),
        };
        let out = self
            .refs
            .entry(serial.to_string())
            .or_insert_with(|| Refs::new("android_elements"))
            .outline_with(roots, &view, ids);
        let mut said = format!(
            "Elements of {} ({serial}). frame=x,y,width,height in android_screenshot pixels.\n",
            d.name
        );
        if let Some(focused) = &out.focused {
            said.push_str(&format!("Focused: {focused}\n"));
        }
        said.push('\n');
        match (out.shown + out.more, filter) {
            (0, Some(filter)) => said.push_str(&format!("(No element's role or name contains {filter:?}.)")),
            (0, None) => said.push_str(
                "(Nothing here to read or tap: a game or a canvas draws everything itself. android_screenshot shows it.)",
            ),
            _ => said.push_str(out.text.trim_end()),
        }
        said
    }

    fn elements(&mut self, args: &Value) -> ToolResult {
        let sdk = sdk()?;
        let (d, serial) = self.ready(&sdk, args)?;
        let (roots, ids) = Self::describe(&sdk, &serial)?;
        let max = opt_f64(args, "max")?.map_or(outline::DEFAULT_MAX, |m| {
            (m.max(1.0) as usize).min(outline::MOST)
        });
        let interactive_only = args
            .get("interactive_only")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        Ok(vec![text(self.outlined(
            &d,
            &serial,
            &roots,
            &ids,
            opt_str(args, "filter"),
            interactive_only,
            max,
        ))])
    }

    fn tap(&mut self, args: &Value) -> ToolResult {
        let by_ref = opt_str(args, "ref");
        let at = ["x", "y"]
            .iter()
            .any(|k| args.get(k).is_some_and(|v| !v.is_null()));
        if by_ref.is_some() && at {
            return Err("Give ref, or x and y, not both.".into());
        }
        let long = args.get("long").and_then(Value::as_bool).unwrap_or(false);
        let sdk = sdk()?;
        let (d, serial) = self.ready(&sdk, args)?;
        let (what, (px, py)) = match by_ref {
            Some(r) => {
                let (roots, _) = Self::describe(&sdk, &serial)?;
                let refs = self
                    .refs
                    .entry(serial.clone())
                    .or_insert_with(|| Refs::new("android_elements"));
                let (seen, now) = refs.find(r, &roots)?;
                let what = seen.describe();
                if now.disabled {
                    return Err(format!("{what} is disabled, so nothing was tapped."));
                }
                let frame = now
                    .frame
                    .ok_or_else(|| format!("{what} doesn't say where it is. Nothing was done."))?;
                let centre = frame.centre();
                if screen(&roots).is_some_and(|s| !s.holds(centre)) {
                    return Err(format!(
                        "{what} is off the screen, so there's nowhere to tap. Nothing was done: swipe it into view and read the elements again."
                    ));
                }
                (what, centre)
            }
            None => {
                let (x, y) = (arg_f64(args, "x")?, arg_f64(args, "y")?);
                (
                    format!("({}, {})", fmt_num(x), fmt_num(y)),
                    self.to_device(&serial, x, y),
                )
            }
        };
        if long {
            droid::long_press(&sdk, &serial, px, py).map_err(err)?;
        } else {
            droid::tap(&sdk, &serial, px, py).map_err(err)?;
        }
        Ok(vec![text(format!(
            "{} {what} on {}.",
            if long { "Long-pressed" } else { "Tapped" },
            d.name
        ))])
    }

    fn wait(&mut self, args: &Value) -> ToolResult {
        let awaited = match (opt_str(args, "text"), opt_str(args, "element")) {
            (None, None) => {
                let ms = arg_f64(args, "ms").map_err(|_| {
                    "Wait for what? Give text or element (or ms, to just pause).".to_string()
                })?;
                let asked = ms;
                let ms = ms.clamp(0.0, 10_000.0);
                if !cfg!(test) && self.user.sleep(Duration::from_millis(ms as u64)) {
                    return Ok(vec![text(trek_ipc::WAIT_CUT)]);
                }
                return Ok(vec![text(if ms < asked {
                    format!(
                        "Waited {} ms, the most one wait takes (you asked for {asked}).",
                        ms as u64
                    )
                } else {
                    format!("Waited {} ms.", ms as u64)
                })]);
            }
            (Some(_), Some(_)) => return Err("Give text or element, not both.".into()),
            (t, e) => Awaited {
                needle: t.or(e).unwrap_or_default(),
                by_text: t.is_some(),
                gone: args.get("gone").and_then(Value::as_bool).unwrap_or(false),
            },
        };
        let within = Duration::from_millis(
            opt_f64(args, "timeout_ms")?
                .unwrap_or(10_000.0)
                .clamp(0.0, 60_000.0) as u64,
        );
        let sdk = sdk()?;
        let (d, serial) = self.ready(&sdk, args)?;
        let what = awaited.what();
        let started = Instant::now();
        loop {
            let (roots, ids) = match Self::describe(&sdk, &serial) {
                Ok(read) => read,
                // The user wrote meanwhile: the wait ends for the message, with no screen to show.
                Err(_) if started.elapsed() < within && self.user.wrote() => {
                    return Ok(vec![text(format!(
                        "{}\n\nThe screen couldn't be read just now.",
                        trek_ipc::WAIT_CUT
                    ))]);
                }
                Err(_) if started.elapsed() < within => {
                    std::thread::sleep(WAIT_POLL);
                    continue;
                }
                Err(e) => return Err(e),
            };
            let (met, waited) = (awaited.met(&roots), started.elapsed());
            let cut = !met && waited < within && self.user.wrote();
            if met || cut || waited >= within {
                let outlined =
                    self.outlined(&d, &serial, &roots, &ids, None, false, outline::DEFAULT_MAX);
                return if cut {
                    Ok(vec![text(format!("{}\n\n{outlined}", trek_ipc::WAIT_CUT))])
                } else if met {
                    Ok(vec![text(format!(
                        "{} after {:.1} s.\n\n{outlined}",
                        if awaited.gone {
                            format!("Gone: {what}")
                        } else {
                            format!("Found {what}")
                        },
                        waited.as_secs_f32()
                    ))])
                } else {
                    Err(format!(
                        "Waited {:.0} s, and {what} {}.\n\n{outlined}",
                        within.as_secs_f32(),
                        if awaited.gone {
                            "is still there"
                        } else {
                            "never showed"
                        }
                    ))
                };
            }
            std::thread::sleep(WAIT_POLL);
        }
    }

    fn swipe(&self, args: &Value) -> ToolResult {
        let (fx, fy) = arg_point(args, "from")?;
        let (tx, ty) = arg_point(args, "to")?;
        let ms = (opt_f64(args, "duration")?.unwrap_or(0.4).clamp(0.05, 10.0) * 1000.0) as u64;
        let sdk = sdk()?;
        let (d, serial) = self.ready(&sdk, args)?;
        droid::swipe(
            &sdk,
            &serial,
            self.to_device(&serial, fx, fy),
            self.to_device(&serial, tx, ty),
            ms,
        )
        .map_err(err)?;
        Ok(vec![text(format!(
            "Swiped from ({}, {}) to ({}, {}) on {}.",
            fmt_num(fx),
            fmt_num(fy),
            fmt_num(tx),
            fmt_num(ty),
            d.name
        ))])
    }

    fn type_text(&self, args: &Value) -> ToolResult {
        let s = arg_str(args, "text")?;
        if s.is_empty() {
            return Err("text is empty".into());
        }
        let sdk = sdk()?;
        let (d, serial) = self.ready(&sdk, args)?;
        let skipped = droid::type_text(&sdk, &serial, s).map_err(err)?;
        let typed = s.chars().count() - skipped;
        Ok(vec![text(if skipped == 0 {
            format!("Typed {typed} characters on {}.", d.name)
        } else {
            format!(
                "Typed {typed} characters on {}; {skipped} outside ASCII (accents, emoji) can't be typed through adb and were left out.",
                d.name
            )
        })])
    }

    fn key(&self, args: &Value) -> ToolResult {
        let name = arg_str(args, "name")?;
        let sdk = sdk()?;
        let (d, serial) = self.ready(&sdk, args)?;
        droid::key(&sdk, &serial, name).map_err(err)?;
        Ok(vec![text(format!(
            "Pressed {} on {}.",
            name.trim(),
            d.name
        ))])
    }

    fn install(&self, args: &Value) -> ToolResult {
        let path = std::path::PathBuf::from(arg_str(args, "apk_path")?);
        if !path.is_file() {
            return Err(format!(
                "{} isn't there (give a built .apk)",
                path.display()
            ));
        }
        let sdk = sdk()?;
        let (d, serial) = self.ready(&sdk, args)?;
        droid::install_apk(&sdk, &serial, &path).map_err(err)?;
        Ok(vec![text(format!(
            "Installed {} on {}.",
            path.display(),
            d.name
        ))])
    }

    fn launch(&self, args: &Value) -> ToolResult {
        let package = arg_str(args, "package")?.trim();
        let sdk = sdk()?;
        let (d, serial) = self.ready(&sdk, args)?;
        droid::launch(&sdk, &serial, package).map_err(err)?;
        Ok(vec![text(format!("Launched {package} on {}.", d.name))])
    }

    fn open_url(&self, args: &Value) -> ToolResult {
        let url = arg_str(args, "url")?.trim();
        let sdk = sdk()?;
        let (d, serial) = self.ready(&sdk, args)?;
        droid::open_url(&sdk, &serial, url).map_err(err)?;
        Ok(vec![text(format!("Opened {url} on {}.", d.name))])
    }
}

fn device_prop() -> Value {
    json!({"type": "string", "description": "From android_list (default: the one running)"})
}

impl rpc::ToolSet for Android {
    fn family(&self) -> &'static str {
        "android"
    }

    fn instructions(&self) -> &'static str {
        INSTRUCTIONS
    }

    fn tools(&self) -> Vec<ToolDef> {
        let device_only = json!({"type": "object", "properties": {"device": device_prop()}});
        vec![
            ToolDef {
                name: "android_list",
                description: "List Android phones (connected over USB with USB debugging on) and virtual devices, with each one's state.",
                input_schema: json!({"type": "object", "properties": {}}),
            },
            ToolDef {
                name: "android_boot",
                description: "Start a virtual device and wait until Android has finished starting.",
                input_schema: json!({
                    "type": "object",
                    "properties": {"device": {"type": "string", "description": "Its name from android_list"}},
                    "required": ["device"],
                }),
            },
            ToolDef {
                name: "android_shutdown",
                description: "Shut down a running virtual device.",
                input_schema: device_only.clone(),
            },
            ToolDef {
                name: "android_screenshot",
                description: "Screenshot a device (longest side ≤ 1568 px); its pixel coordinates are what android_tap and android_swipe take.",
                input_schema: device_only.clone(),
            },
            ToolDef {
                name: "android_elements",
                description: "The screen as an outline, one element a line: role, name, value, state, [id=…] and frame (x,y,width,height in android_screenshot pixels), with a ref like [ref=e12] on each one you can tap. Read it before a screenshot: names and places are exact.",
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "filter": {"type": "string", "description": "Only elements whose role, name or id contains this"},
                        "interactive_only": {"type": "boolean"},
                        "max": {"type": "integer", "description": "Most elements shown (default 150)"},
                        "device": device_prop(),
                    },
                }),
            },
            ToolDef {
                name: "android_tap",
                description: "Tap the element `ref` names (refused if it changed since you read it), or at (x, y) in android_screenshot pixels. `long`: a long press.",
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "ref": {"type": "string", "description": "From android_elements, e.g. \"e12\""},
                        "x": {"type": "number"},
                        "y": {"type": "number"},
                        "long": {"type": "boolean"},
                        "device": device_prop(),
                    },
                }),
            },
            ToolDef {
                name: "android_wait",
                description: "Wait until `text` or an `element` shows on the screen (`gone`: until it goes), answered with the screen's fresh elements; or pause for `ms` milliseconds (max 10000).",
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "text": {"type": "string"},
                        "element": {"type": "string"},
                        "gone": {"type": "boolean"},
                        "timeout_ms": {"type": "integer", "description": "Default 10000, at most 60000"},
                        "ms": {"type": "integer", "minimum": 0, "maximum": 10000},
                        "device": device_prop(),
                    },
                }),
            },
            ToolDef {
                name: "android_swipe",
                description: "Swipe from `from` to `to` in android_screenshot pixels (scroll a list by swiping up).",
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "from": point_schema("Start point"),
                        "to": point_schema("End point"),
                        "duration": {"type": "number", "description": "Seconds (default 0.4)"},
                        "device": device_prop(),
                    },
                    "required": ["from", "to"],
                }),
            },
            ToolDef {
                name: "android_type",
                description: "Type text into the focused field (tap it first). ASCII only: adb can't type accents or emoji.",
                input_schema: json!({
                    "type": "object",
                    "properties": {"text": {"type": "string"}, "device": device_prop()},
                    "required": ["text"],
                }),
            },
            ToolDef {
                name: "android_key",
                description: "Press a key: back, home, recents, enter, delete, power, volume up, volume down, tab, escape, or a KEYCODE_ name.",
                input_schema: json!({
                    "type": "object",
                    "properties": {"name": {"type": "string"}, "device": device_prop()},
                    "required": ["name"],
                }),
            },
            ToolDef {
                name: "android_install",
                description: "Install a built .apk (e.g. app/build/outputs/apk/debug/app-debug.apk), replacing an installed one.",
                input_schema: json!({
                    "type": "object",
                    "properties": {"apk_path": {"type": "string"}, "device": device_prop()},
                    "required": ["apk_path"],
                }),
            },
            ToolDef {
                name: "android_launch",
                description: "Launch an installed app by its package name (e.g. com.example.app, com.android.chrome).",
                input_schema: json!({
                    "type": "object",
                    "properties": {"package": {"type": "string"}, "device": device_prop()},
                    "required": ["package"],
                }),
            },
            ToolDef {
                name: "android_open_url",
                description: "Open a URL (a web link or an app's deep link) on a device.",
                input_schema: json!({
                    "type": "object",
                    "properties": {"url": {"type": "string"}, "device": device_prop()},
                    "required": ["url"],
                }),
            },
        ]
    }

    fn call(&mut self, name: &str, args: &Value) -> ToolResult {
        match name {
            "android_list" => self.list(),
            "android_boot" => self.boot(args),
            "android_shutdown" => self.shutdown(args),
            "android_screenshot" => self.screenshot(args),
            "android_elements" => self.elements(args),
            "android_tap" => self.tap(args),
            "android_wait" => self.wait(args),
            "android_swipe" => self.swipe(args),
            "android_type" => self.type_text(args),
            "android_key" => self.key(args),
            "android_install" => self.install(args),
            "android_launch" => self.launch(args),
            "android_open_url" => self.open_url(args),
            other => Err(format!("Unknown tool {other}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rpc::ToolSet as _;

    const SCREEN: &str = r#"<?xml version='1.0' encoding='UTF-8' standalone='yes' ?><hierarchy rotation="0"><node index="0" text="" resource-id="" class="android.widget.FrameLayout" package="com.example" content-desc="" checkable="false" checked="false" clickable="false" enabled="true" focusable="false" focused="false" scrollable="false" long-clickable="false" password="false" selected="false" bounds="[0,0][1080,2400]"><node index="0" text="Sign in" resource-id="com.example:id/title" class="android.widget.TextView" package="com.example" content-desc="" checkable="false" checked="false" clickable="false" enabled="true" focusable="false" focused="false" scrollable="false" long-clickable="false" password="false" selected="false" bounds="[48,200][1032,280]" /><node index="1" text="toby@example.com" resource-id="com.example:id/email" class="android.widget.EditText" package="com.example" content-desc="" checkable="false" checked="false" clickable="true" enabled="true" focusable="true" focused="true" scrollable="false" long-clickable="true" password="false" selected="false" hint="Email" bounds="[48,320][1032,440]" /><node index="2" text="hunter2" resource-id="com.example:id/password" class="android.widget.EditText" package="com.example" content-desc="Password" checkable="false" checked="false" clickable="true" enabled="true" focusable="true" focused="false" scrollable="false" long-clickable="true" password="true" selected="false" bounds="[48,480][1032,600]" /><node index="3" text="" resource-id="com.example:id/remember" class="android.widget.CheckBox" package="com.example" content-desc="Remember me" checkable="true" checked="true" clickable="true" enabled="true" focusable="true" focused="false" scrollable="false" long-clickable="false" password="false" selected="false" bounds="[48,640][540,720]" /><node index="4" text="Continue" resource-id="com.example:id/go" class="android.widget.Button" package="com.example" content-desc="" checkable="false" checked="false" clickable="true" enabled="false" focusable="true" focused="false" scrollable="false" long-clickable="false" password="false" selected="false" bounds="[48,760][1032,880]" /></node></hierarchy>"#;

    #[test]
    fn the_screen_reads_as_an_outline_from_uiautomators_dump() {
        let (roots, ids) = parse_tree(SCREEN).unwrap();
        let mut refs = Refs::new("android_elements");
        let view = View {
            filter: None,
            interactive_only: false,
            max: 150,
            scale: 2400.0 / 1568.0,
            origin: (0.0, 0.0),
            shows: screen(&roots),
        };
        let out = refs.outline_with(&roots, &view, &ids);
        let text = out.text;
        assert!(text.contains("text \"Sign in\""), "{text}");
        assert!(
            text.contains("text field \"Email\""),
            "the hint names a field: {text}"
        );
        assert!(text.contains("toby@example.com"), "{text}");
        assert!(
            !text.contains("hunter2"),
            "a password's value is never read out: {text}"
        );
        assert!(text.contains("checkbox \"Remember me\""), "{text}");
        assert!(text.contains("button \"Continue\""), "{text}");
        assert!(
            text.contains("[id=email]"),
            "the app's own ids, without its package: {text}"
        );
        assert!(text.contains("[ref=e"), "{text}");
        assert_eq!(
            out.focused.as_deref().map(|f| f.contains("Email")),
            Some(true)
        );
    }

    #[test]
    fn a_refused_tap_on_a_disabled_button_and_frames_in_screenshot_pixels() {
        let (roots, _) = parse_tree(SCREEN).unwrap();
        let go = &roots[0].children[4];
        assert!(go.disabled);
        assert_eq!(
            go.frame,
            Some(Frame {
                x: 48.0,
                y: 760.0,
                w: 984.0,
                h: 120.0
            })
        );
        assert_eq!(
            bounds("[0,0][1080,2400]").map(|f| (f.w, f.h)),
            Some((1080.0, 2400.0))
        );
    }

    #[test]
    fn a_tall_screenshot_is_fitted_and_its_pixels_mapped_back() {
        let (w, h) = (1080u32, 2400u32);
        let mut raw = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut raw, w, h);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            let mut wr = enc.write_header().unwrap();
            wr.write_image_data(&vec![128u8; (w * h * 4) as usize])
                .unwrap();
        }
        let (png, tw, th, factor) = fit_png(&raw).unwrap();
        assert_eq!(th, MAX_IMAGE_SIDE);
        assert_eq!(tw, 706);
        assert!((factor - 1080.0 / 706.0).abs() < 1e-9);
        assert_eq!(crate::util::png_size(&png), Some((tw, th)));
    }

    #[test]
    fn the_tools_offer_elements_before_screenshots() {
        let a = Android::default();
        let names: Vec<_> = a.tools().iter().map(|t| t.name).collect();
        assert!(names.contains(&"android_elements") && names.contains(&"android_tap"));
        assert!(a.instructions().contains("android_elements first"));
    }
}

#[cfg(test)]
mod rows {
    #[test]
    fn a_clickable_row_is_named_by_the_words_inside_it() {
        let xml = r#"<hierarchy><node class="android.widget.LinearLayout" clickable="true" enabled="true" bounds="[0,461][1080,612]"><node class="android.widget.ImageView" bounds="[55,515][96,556]" /><node class="android.widget.RelativeLayout" bounds="[96,468][1080,603]"><node class="android.widget.TextView" text="Network &amp; internet" bounds="[123,496][408,542]" /><node class="android.widget.TextView" text="Mobile, Wi‑Fi, hotspot" bounds="[123,542][352,575]" /><node class="android.widget.TextView" text="third" bounds="[0,0][1,1]" /></node></node></hierarchy>"#;
        let (roots, _) = super::parse_tree(xml).unwrap();
        assert_eq!(roots[0].role, "button");
        assert_eq!(roots[0].name, "Network & internet · Mobile, Wi‑Fi, hotspot");
    }
}
