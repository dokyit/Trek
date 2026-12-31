//! `designs …` and `perf board …`: the board of screens, driven and measured.
//!
//! - `designs fill <n> <folder>`: a new board of `n` frames, rows of twenty, from the pictures in
//!   `folder` one after the other.
//! - `designs add <file>`: a picture, as dropped on the board.
//! - `designs pages <n> <folder>`: a new board of `n` frames that are pages, from the `*.html` in
//!   `folder` one after the other, each run and pictured. Logs what each took.
//! - `designs hold <n> <folder>`: `n` such pages running at once, out of sight, to be weighed;
//!   0 lets them go.
//! - `designs try <seconds> held|loose <file>`: the page in `file` runs out of sight and its
//!   `globalThis.report` is logged, as Trek holds one or, for comparison, with no policy and
//!   nothing switched off.
//! - `designs scale <per cent>`: pages are pictured as on a display of that scale (Windows); 0: as
//!   on this one.
//! - `designs click <x> <y>`: a click in the open page, in points from its top left corner on screen.
//! - `designs keys page|trek`: fails unless that is who has the keyboard.
//! - `designs escape`: Esc as macOS sends it, to whoever has the keyboard.
//! - `designs point`, `designs part <words>`: point at the parts of the picked page; change the
//!   one that's pointed at.
//! - `designs build <folder> <words>`: the picked screens, handed over to be built there.
//! - `designs export web|picture|pdf picked|board <folder>`: what ⌘E makes, written there.
//! - `designs rest`: wait until nothing moves and every picture is as sharp as it gets.
//! - `designs chat <file.json>`: the board's chat, as the file has it
//! - `designs expect at <name>|frames <n>|part <name>|jobs <n>|zoom <n>-<n>`
//! - `perf board pan|zoom|walk <steps> <label>`: the wheel, ⌘ and the wheel, or the arrows, each
//!   step sent once the frame before is painted. Logs the main thread's work for a frame, how
//!   long from one frame to the next, and what the pictures weigh.

use crate::designs::{DesignsView, live};
use crate::perf::{Frame, ms, summarize};
use crate::workspace::{Route, Workspace};
use gpui_kit::*;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use trek_core::designs::page::Files;

fn view(
    ws: &Entity<Workspace>,
    cx: &mut AsyncApp,
) -> anyhow::Result<(AnyWindowHandle, Entity<DesignsView>)> {
    let main = cx
        .update(|cx| ws.read(cx).main_window)
        .ok_or_else(|| anyhow::anyhow!("no main window"))?;
    let view = main.update(cx, |root, _, cx| {
        let root = root.downcast::<gpui_kit::component::Root>().ok()?;
        let trek = root.read(cx).view().clone();
        let trek = trek.downcast::<crate::root::TrekWindow>().ok()?;
        Some(trek.read(cx).designs.clone())
    })?;
    Ok((main, view.ok_or_else(|| anyhow::anyhow!("no board view"))?))
}

thread_local! {
    static HELD: std::cell::RefCell<Vec<crate::artifact::native::NativeSurface>> =
        const { std::cell::RefCell::new(vec![]) };
}

async fn hold(
    ws: &Entity<Workspace>,
    n: usize,
    files: &[PathBuf],
    cx: &mut AsyncApp,
) -> anyhow::Result<()> {
    let window = live::window(ws, cx).map_err(anyhow::Error::msg)?;
    let began = Instant::now();
    for i in 0..n {
        let files = std::rc::Rc::new(Files::beside(&files[i % files.len()])?);
        let (page, heard) =
            live::run(files, 1440., false, window, cx).map_err(anyhow::Error::msg)?;
        let until = Instant::now() + live::LIMIT;
        live::loaded(&heard, until, cx)
            .await
            .map_err(anyhow::Error::msg)?;
        HELD.with_borrow_mut(|held| held.push(page));
    }
    tracing::info!("perf: board hold n={n} took_ms={}", ms(began.elapsed()));
    Ok(())
}

async fn pages(
    ws: &Entity<Workspace>,
    view: &Entity<DesignsView>,
    n: usize,
    files: &[PathBuf],
    cx: &mut AsyncApp,
) -> anyhow::Result<()> {
    use trek_core::designs::{self, GAP, ROW_GAP};
    let mut kept = designs::create_in(&designs::designs_dir(), "Pages")?;
    let (mut x, mut y, mut tall) = (0., 0., 0f32);
    let (mut took, mut failed) = (vec![], 0);
    let began = Instant::now();
    crate::perf::record();
    for i in 0..n {
        let html = files[i % files.len()].clone();
        let width = [1440., 1440., 834., 390.][i / files.len() % 4];
        let one = crate::designs::page_file(html.clone(), width, kept.dir.clone(), ws, cx).await;
        let mut f = match one {
            Ok((f, _, t)) => {
                took.push(t);
                f
            }
            Err(why) => {
                failed += 1;
                tracing::warn!("designs: {}: {why}", html.display());
                continue;
            }
        };
        if i > 0 && i % 20 == 0 {
            (x, y, tall) = (0., y + tall + ROW_GAP, 0.);
        }
        (f.x, f.y) = (x, y);
        x += f.w + GAP;
        tall = tall.max(f.h);
        kept.board.frames.push(f);
    }
    let all = began.elapsed();
    let _ = crate::perf::take_recorded();
    designs::save(&kept)?;
    let of = |part: fn(&live::Took) -> Duration| {
        let each: Vec<Duration> = took.iter().map(part).collect();
        let s = summarize(&each, Duration::MAX);
        format!("{}/{}/{}", ms(s.p50), ms(s.p95), ms(s.max))
    };
    tracing::info!(
        "perf: board pages n={n} failed={failed} all_ms={} p50/p95/max made={} loaded={} laid_out={} pictured={} kept={} whole={}",
        ms(all),
        of(|t| t.made),
        of(|t| t.loaded),
        of(|t| t.laid_out),
        of(|t| t.pictured),
        of(|t| t.kept),
        of(|t| t.made + t.loaded + t.laid_out + t.pictured + t.kept),
    );
    cx.update(|cx| {
        ws.update(cx, |ws, cx| ws.navigate(Route::Designs, cx));
        view.update(cx, |view, cx| view.show(kept, cx));
    });
    let pause = Duration::from_millis(100);
    cx.background_executor().timer(pause).await;
    rest(view, cx).await
}

async fn rest(view: &Entity<DesignsView>, cx: &mut AsyncApp) -> anyhow::Result<()> {
    let began = Instant::now();
    while !cx.update(|cx| view.read(cx).at_rest()) {
        anyhow::ensure!(
            began.elapsed() < Duration::from_secs(60),
            "designs rest: still at it after 60 s"
        );
        cx.background_executor()
            .timer(Duration::from_millis(10))
            .await;
    }
    Ok(())
}

pub async fn designs(ws: &Entity<Workspace>, arg: &str, cx: &mut AsyncApp) -> anyhow::Result<()> {
    let (what, rest_of) = arg.split_once(' ').unwrap_or((arg, ""));
    let (main, view) = view(ws, cx)?;
    match what {
        "fill" => {
            let (n, folder) = (rest_of.split_once(' '))
                .ok_or_else(|| anyhow::anyhow!("designs fill <n> <folder>"))?;
            let (n, folder) = (n.parse::<usize>()?, PathBuf::from(folder));
            let kept = cx
                .background_spawn(async move { crate::designs::filled(n, &folder) })
                .await?;
            cx.update(|cx| {
                ws.update(cx, |ws, cx| ws.navigate(Route::Designs, cx));
                view.update(cx, |view, cx| view.show(kept, cx));
            });
            cx.background_executor()
                .timer(Duration::from_millis(100))
                .await;
            rest(&view, cx).await
        }
        "pages" | "hold" => {
            let (n, folder) = (rest_of.split_once(' ')).unwrap_or((rest_of, ""));
            let n = n.parse::<usize>()?;
            HELD.with_borrow_mut(Vec::clear);
            if n == 0 {
                return Ok(());
            }
            let mut files: Vec<PathBuf> = (std::fs::read_dir(folder)?.flatten())
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "html"))
                .collect();
            files.sort();
            anyhow::ensure!(!files.is_empty(), "no pages in {folder}");
            match what {
                "pages" => pages(ws, &view, n, &files, cx).await,
                _ => hold(ws, n, &files, cx).await,
            }
        }
        "try" => {
            let mut args = rest_of.splitn(3, ' ');
            let (secs, how, file) = (args.next(), args.next(), args.next());
            let secs: u64 = secs.unwrap_or_default().parse()?;
            let file = PathBuf::from(file.unwrap_or_default());
            let files = std::rc::Rc::new(Files::beside(&file)?);
            let window = live::window(ws, cx).map_err(anyhow::Error::msg)?;
            let loose = how == Some("loose");
            let (page, _heard) =
                live::run(files, 1440., loose, window, cx).map_err(anyhow::Error::msg)?;
            let ms = Duration::from_millis(200);
            let until = Instant::now() + Duration::from_secs(secs);
            let mut last = String::new();
            // The page's own word, from its own world: the last one before it went or time is up.
            while Instant::now() < until {
                cx.background_executor().timer(ms).await;
                let (tx, rx) = async_channel::bounded(1);
                let _ = page.web().evaluate_script_with_callback(
                    "JSON.stringify(globalThis.report || null)",
                    move |said| drop(tx.try_send(said)),
                );
                cx.background_executor().timer(ms).await;
                if let Ok(said) = rx.try_recv()
                    && said.len() > 8
                {
                    last = said;
                }
            }
            tracing::info!("designs: try how={} said={last}", how.unwrap_or_default());
            Ok(())
        }
        #[cfg(windows)]
        "scale" => {
            crate::artifact::native::test_scale(rest_of.parse()?);
            Ok(())
        }
        // A click in the running page; Esc as the system hands it on; who has the keys.
        "click" => {
            let (x, y) = (rest_of.split_once(' '))
                .ok_or_else(|| anyhow::anyhow!("designs click <x> <y>"))?;
            let (x, y) = (x.parse()?, y.parse()?);
            cx.update(|cx| view.read(cx).click_live(x, y))
                .map_err(anyhow::Error::msg)
        }
        "escape" => main.update(cx, |_, window, _| {
            crate::artifact::shots_keys(window, "escape")
        })?,
        "keys" => {
            let who = main.update(cx, |_, window, _| crate::artifact::keys_holder(window))?;
            let page = who != "trek";
            anyhow::ensure!(page == (rest_of == "page"), "designs keys: {who} has them");
            Ok(())
        }
        // An empty board, whatever was made before.
        "new" => {
            cx.update(|cx| view.update(cx, |view, cx| view.new_board(rest_of, cx)));
            Ok(())
        }
        "add" => {
            let path = PathBuf::from(rest_of);
            cx.update(|cx| view.update(cx, |view, cx| view.add_file(path, cx)));
            Ok(())
        }
        // Point at the parts of the picked page; change the one pointed at; hand the picked ones
        // over to be built in the project in `folder`.
        "point" => {
            cx.update(|cx| view.update(cx, |view, cx| view.point(cx)));
            Ok(())
        }
        "part" => {
            let words = rest_of.to_string();
            cx.update(|cx| view.update(cx, |view, cx| view.change_part(words, vec![], cx)));
            Ok(())
        }
        "build" => {
            let (folder, more) = rest_of.split_once(' ').unwrap_or((rest_of, ""));
            let (folder, more) = (PathBuf::from(folder), more.to_string());
            anyhow::ensure!(folder.is_dir(), "designs build <folder> <words>");
            cx.update(|cx| {
                let prefs = ws.read(cx).prefs();
                view.update(cx, |view, cx| view.build(folder, prefs, more, cx))
            });
            Ok(())
        }
        "export" => {
            use crate::designs::As;
            let mut words = rest_of.splitn(3, ' ');
            let as_ = match words.next() {
                Some("web") => As::Web,
                Some("picture") => As::Picture,
                Some("pdf") => As::Pdf,
                _ => anyhow::bail!("designs export web|picture|pdf picked|board <folder>"),
            };
            let whole = words.next() == Some("board");
            let to = PathBuf::from(words.next().unwrap_or_default());
            anyhow::ensure!(to.is_dir(), "designs export: no folder {}", to.display());
            cx.update(|cx| view.update(cx, |view, cx| view.export_there(as_, whole, to, cx)))
        }
        "chat" => {
            let file = PathBuf::from(rest_of);
            cx.update(|cx| view.update(cx, |view, cx| view.act_chat(&file, cx)))
        }
        "rest" => rest(&view, cx).await,
        // A file is read and a page drawn at their own pace: what isn't so yet may be in a moment.
        "expect" => {
            let until = Instant::now() + Duration::from_secs(20);
            loop {
                let so = cx.update(|cx| view.read(cx).expect(rest_of));
                if so.is_ok() || Instant::now() > until {
                    return so;
                }
                let pause = Duration::from_millis(50);
                cx.background_executor().timer(pause).await;
            }
        }
        _ => anyhow::bail!("designs: no command {what:?}"),
    }
}

pub async fn perf(ws: &Entity<Workspace>, args: &[&str], cx: &mut AsyncApp) -> anyhow::Result<()> {
    let how = args.first().copied().unwrap_or_default();
    let steps: usize = args.get(1).and_then(|n| n.parse().ok()).unwrap_or(300);
    let label = args.get(2).copied().unwrap_or(how);
    let (main, view) = view(ws, cx)?;
    let made = cx.update(|cx| view.read(cx).weight().2);
    crate::perf::record();
    // Since when, and until when, the view moves by itself after an arrow.
    let mut glides: Vec<(Instant, Instant)> = vec![];
    for n in 0..steps {
        let (tx, rx) = crate::perf::next_frame();
        main.update(cx, |_, window, cx| -> anyhow::Result<()> {
            let size = window.viewport_size();
            let position = point(size.width / 2., size.height / 2.);
            if n == 0 {
                let over = MouseMoveEvent {
                    position,
                    pressed_button: None,
                    modifiers: Modifiers::default(),
                };
                window.dispatch_event(over.to_platform_input(), cx);
            }
            // There and back, so a run ends about where it began.
            let back = if n < steps / 2 { 1. } else { -1. };
            match how {
                "pan" | "zoom" => {
                    let (by, modifiers) = match how {
                        "pan" => (point(px(-24. * back), px(-7. * back)), Modifiers::default()),
                        _ => (point(px(0.), px(-6. * back)), Modifiers::secondary_key()),
                    };
                    let event = ScrollWheelEvent {
                        position,
                        delta: ScrollDelta::Pixels(by),
                        modifiers,
                        ..Default::default()
                    };
                    window.dispatch_event(event.to_platform_input(), cx);
                }
                "walk" => {
                    // Along the rows, with a step down now and then.
                    let key = match (n % 10, back > 0.) {
                        (9, true) => "down",
                        (9, false) => "up",
                        (_, true) => "right",
                        (_, false) => "left",
                    };
                    let now = Instant::now();
                    glides.push((now, now + crate::designs::GLIDE));
                    window.dispatch_keystroke(Keystroke::parse(key)?, cx);
                }
                _ => anyhow::bail!("perf board pan|zoom|walk"),
            }
            Ok(())
        })??;
        super::painted_within(tx, rx, Duration::from_millis(500), cx).await;
        if how == "walk" {
            // As fast as an arrow is pressed by someone who looks: the glide ends in between.
            cx.background_executor()
                .timer(Duration::from_millis(230))
                .await;
        }
    }
    let frames = crate::perf::take_recorded();
    let took: Vec<Duration> = frames.iter().map(Frame::took).collect();
    let moving = |w: &[Frame]| {
        let within = |(from, to): &(Instant, Instant)| *from <= w[0].painted && w[1].painted <= *to;
        glides.is_empty() || glides.iter().any(within)
    };
    // A frame drawn once the view stands still (a sharper copy came) is late for nothing.
    let apart: Vec<Duration> = (frames.windows(2).filter(|w| moving(w)))
        .map(|w| w[1].painted.saturating_duration_since(w[0].painted))
        .collect();
    // Half a refresh late is one missed: the display's own beat is the median.
    let beat = summarize(&apart, Duration::MAX).p50;
    let between = summarize(&apart, beat.mul_f32(1.5));
    let p99 = {
        let mut sorted = took.clone();
        sorted.sort_unstable();
        (sorted.get(sorted.len() * 99 / 100).copied()).unwrap_or_default()
    };
    // Where in a glide the late ones are: how long after the arrow, how long, and the frame's work.
    let late: Vec<String> = (frames.windows(2).filter(|w| moving(w)))
        .filter_map(|w| {
            let gap = w[1].painted.saturating_duration_since(w[0].painted);
            let (from, _) = glides.iter().rfind(|(from, _)| *from <= w[0].painted)?;
            (gap > beat.mul_f32(1.5)).then(|| {
                let since = w[0].painted.saturating_duration_since(*from);
                format!("{}+{}({})", ms(since), ms(gap), ms(w[1].took()))
            })
        })
        .collect();
    if !late.is_empty() {
        tracing::info!("perf: board late label={label} {}", late.join(" "));
    }
    let (small, sharp, now) = cx.update(|cx| view.read(cx).weight());
    tracing::info!(
        "perf: board how={how} label={label} steps={steps} frames={} {} work_p99={} work_over_8ms={} {} small_kb={} sharp_kb={} made={}",
        frames.len(),
        summarize(&took, crate::perf::BUDGET).pairs("work_"),
        ms(p99),
        summarize(&took, crate::perf::BUDGET / 2).over,
        between.pairs("apart_"),
        small / 1024,
        sharp / 1024,
        now - made,
    );
    Ok(())
}
