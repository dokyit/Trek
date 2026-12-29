//! Bringing a screen onto the board: a picture pasted or dropped, or a page from the Browser.
//! It's read, checked and written into the board's folder off the main thread, and only then put
//! on the board.

use super::{DesignsView, live, pics};
use crate::artifact::down;
use crate::panels::browser::bring::Take;
use crate::workspace::{Route, WorkspaceEvent};
use gpui_kit::*;
use image::RgbaImage;
use std::path::PathBuf;
use trek_core::designs::real::Real;
use trek_core::designs::style::Measured;
use trek_core::designs::{self, Frame, Kind};

pub enum Source {
    Bytes(Vec<u8>),
    File(PathBuf),
}

/// A page, or a part of one, as the Browser took it.
pub struct Page {
    pub name: String,
    pub address: String,
    /// The picture, and how large it was in the Browser, in points.
    pub png: Vec<u8>,
    pub width: f32,
    pub part: bool,
    /// How the page looks, measured; nothing of a part.
    pub style: Option<Measured>,
    /// What's on it, for an agent that's to draw it anew; nothing of a part.
    pub real: Option<Box<Real>>,
}

/// What came of reading one: the frame, its place still to be found.
pub(super) struct Ready {
    pub frame: Frame,
    pub base: Vec<u8>,
    pub small: Vec<u8>,
    pub style: Option<Measured>,
    pub real: Option<Box<Real>>,
}

/// The longest name a frame is given, and the longest address kept with one.
const NAME: usize = 120;
const ADDRESS: usize = 2048;

type Read = Box<dyn FnOnce() -> anyhow::Result<Ready> + Send>;

/// What's on its way onto the board in `.0`.
pub(super) struct Coming(PathBuf, Read);

impl DesignsView {
    pub(super) fn bring_picture(&mut self, from: Source, cx: &mut Context<Self>) {
        if let Source::File(path) = &from
            && (path.extension()).is_some_and(|e| ["html", "htm"].iter().any(|h| e == *h))
        {
            return self.bring_html(path.clone(), cx);
        }
        self.bring(move || picture(from), cx);
    }

    /// A page of someone's own, from its file: kept with the files it names, and pictured. One
    /// at a time, as each runs for a moment.
    fn bring_html(&mut self, html: PathBuf, cx: &mut Context<Self>) {
        let Some(dir) = self.kept.as_ref().map(|k| k.dir.clone()) else {
            return;
        };
        self.html.push_back((html, dir));
        if self.picturing.is_none() {
            self.picturing = Some(cx.spawn(async move |this, cx| {
                loop {
                    let next = this.update(cx, |this, _| {
                        let next = this.html.pop_front();
                        if next.is_none() {
                            this.picturing = None;
                        }
                        (next, this.workspace.clone())
                    });
                    let Ok((Some((html, dir)), ws)) = next else {
                        return;
                    };
                    let made = page_file(html, 1440., dir.clone(), &ws, cx).await;
                    let _ = this.update(cx, |this, cx| match made {
                        Ok(_) if this.kept.as_ref().is_none_or(|k| k.dir != dir) => this.tell(
                            "That screen wasn’t added: another board was opened meanwhile.",
                            cx,
                        ),
                        Ok((frame, style, _)) => this.add_learned(frame, style, cx),
                        Err(why) => {
                            let why = down::shown(&why.to_string());
                            this.tell(format!("That couldn’t be brought in: {why}"), cx)
                        }
                    });
                }
            }));
        }
        cx.notify();
    }

    /// Have the page in the Browser taken, this much of it.
    pub(super) fn take(&mut self, take: Take, cx: &mut Context<Self>) {
        // One at a time. A part that's still to be clicked gives way to the next.
        if (self.taking.as_ref()).is_some_and(|(now, _)| *now != Take::Part || take == Take::Part) {
            return;
        }
        self.taking = Some((take, Task::ready(())));
        self.say(taking_words(take), cx);
        (self.workspace).update(cx, |_, cx| cx.emit(WorkspaceEvent::BringPage(Some(take))));
    }

    /// Nothing more from the Browser. A page that's being taken still comes.
    pub(super) fn leave_browser(&mut self, cx: &mut Context<Self>) {
        self.from_browser = false;
        if matches!(self.taking, Some((Take::Part, _))) {
            self.taking = None;
            (self.workspace).update(cx, |_, cx| cx.emit(WorkspaceEvent::BringPage(None)));
        }
        cx.notify();
    }

    /// A page is on its way from the Browser (none: there is no Browser open).
    pub fn page_coming(
        &mut self,
        page: Option<async_channel::Receiver<Result<Page, String>>>,
        cx: &mut Context<Self>,
    ) {
        let Some(page) = page else {
            self.taking = None;
            return self.tell("Open a page in the Browser first.", cx);
        };
        let task = cx.spawn(async move |this, cx| {
            let page = page.recv().await;
            let _ = this.update(cx, |this, cx| {
                let task = this.taking.take();
                // The click was in the page, which has the keyboard since: the board takes it back.
                (this.workspace).update(cx, |ws, cx| {
                    if ws.route == Route::Designs {
                        cx.emit(WorkspaceEvent::FocusComposer);
                    }
                });
                match page {
                    Ok(Ok(page)) => this.bring(move || page_frame(page), cx),
                    Ok(Err(why)) => this.tell(why, cx),
                    // The user left picking a part.
                    Err(_) => cx.notify(),
                }
                // This one, which ends here.
                if let Some((_, task)) = task {
                    task.detach();
                }
            });
        });
        match &mut self.taking {
            Some((_, waits)) => *waits = task,
            None => task.detach(),
        }
    }

    fn bring(
        &mut self,
        read: impl FnOnce() -> anyhow::Result<Ready> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let Some(dir) = self.kept.as_ref().map(|k| k.dir.clone()) else {
            return;
        };
        self.coming.push_back(Coming(dir, Box::new(read)));
        if self.coming.len() == 1 {
            self.bring_next(cx);
        }
        cx.notify();
    }

    /// The first of those that are coming: one at a time, as a large picture takes hundreds of
    /// megabytes while it's read. It stays the first until it's here.
    fn bring_next(&mut self, cx: &mut Context<Self>) {
        let Some(Coming(dir, read)) = self.coming.front_mut() else {
            return;
        };
        let (dir, read) = (
            dir.clone(),
            std::mem::replace(read, Box::new(|| anyhow::bail!(""))),
        );
        let board = dir.clone();
        cx.spawn(async move |this, cx| {
            let ready = cx
                .background_spawn(async move {
                    let ready = read()?;
                    designs::keep_pictures(&dir, &ready.frame.id, &ready.base, &ready.small)?;
                    if let Some(real) = ready.real {
                        super::real::keep_later(*real, dir, ready.frame.id.clone());
                    }
                    anyhow::Ok((ready.frame, ready.style))
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.coming.pop_front();
                match ready {
                    // Another board since: its pictures are in the first one's folder.
                    Ok(_) if this.kept.as_ref().is_none_or(|k| k.dir != board) => this.tell(
                        "That screen wasn’t added: another board was opened meanwhile.",
                        cx,
                    ),
                    Ok((frame, style)) => this.add_learned(frame, style, cx),
                    Err(why) => this.tell(format!("That couldn’t be brought in: {why}"), cx),
                }
                this.bring_next(cx);
            });
        })
        .detach();
    }
}

/// The page in the file `html`, as a frame of the board in `dir`: what it names is copied into
/// the board, and its picture made, `width` points wide.
pub async fn page_file(
    html: PathBuf,
    width: f32,
    dir: PathBuf,
    workspace: &Entity<crate::workspace::Workspace>,
    cx: &AsyncApp,
) -> anyhow::Result<(Frame, Option<Measured>, live::Took)> {
    use trek_core::designs::page::Files;
    let files = cx
        .background_spawn({
            let html = html.clone();
            async move { Files::beside(&html) }
        })
        .await?;
    let files = std::rc::Rc::new(files);
    let window = live::window(workspace, cx).map_err(anyhow::Error::msg)?;
    let asks = live::Asks {
        style: true,
        ..live::Asks::default()
    };
    let still = live::still(files.clone(), (width, live::TALL), asks, window, cx)
        .await
        .map_err(anyhow::Error::msg)?;
    let files = Files::clone(&files);
    let (style, mut took) = (still.style, still.took);
    let at = std::time::Instant::now();
    let frame = cx
        .background_spawn(async move {
            let name = trek_core::artifact::title(&files.html())
                .or_else(|| html.file_stem().map(|n| n.to_string_lossy().to_string()));
            let ready = page_ready(name, width, still.pixels)?;
            keep_page(&dir, &files, &ready)?;
            pics::free(ready.base);
            anyhow::Ok(ready.frame)
        })
        .await?;
    took.kept = at.elapsed();
    Ok((frame, style, took))
}

/// The frame of a page that was pictured `width` points wide.
pub(super) fn page_ready(
    name: Option<String>,
    width: f32,
    pixels: RgbaImage,
) -> anyhow::Result<Ready> {
    let k = pixels.width() as f32 / width;
    let size = (width, (pixels.height() as f32 / k).round());
    let kind = Kind::of_width(width);
    let mut ready = ready(&name.unwrap_or_default(), kind, size, vec![], pixels)?;
    ready.frame.page = true;
    Ok(ready)
}

/// Its files and its pictures, into the board's folder.
pub(super) fn keep_page(
    dir: &std::path::Path,
    files: &trek_core::designs::page::Files,
    ready: &Ready,
) -> anyhow::Result<()> {
    designs::keep_pictures(dir, &ready.frame.id, &ready.base, &ready.small)?;
    files.keep(dir, &ready.frame.id)?;
    Ok(())
}

/// What the strip says while a page is taken.
pub(super) fn taking_words(take: Take) -> &'static str {
    match take {
        Take::Part => "Click a part of the page",
        Take::InView | Take::Whole => "Taking the page…",
    }
}

fn picture(from: Source) -> anyhow::Result<Ready> {
    let (bytes, name) = match from {
        Source::Bytes(bytes) => (bytes, "Pasted picture".to_string()),
        Source::File(path) => {
            let size = std::fs::metadata(&path)?.len();
            anyhow::ensure!(size <= designs::PICTURE_CAP, "the file is too large.");
            let name = path.file_stem().map(|n| n.to_string_lossy().to_string());
            (std::fs::read(&path)?, name.unwrap_or("Picture".into()))
        }
    };
    let (whole, turned) = decoded(&bytes)?;
    let per_point = pixels_per_point(&bytes);
    // Turned as its file says, it's another picture than the file's.
    let bytes = if turned { vec![] } else { bytes };
    let size = (
        whole.width() as f32 / per_point,
        whole.height() as f32 / per_point,
    );
    ready(&name, Kind::Picture, size, bytes, whole)
}

pub(super) fn page_frame(page: Page) -> anyhow::Result<Ready> {
    let (whole, _) = decoded(&page.png)?;
    let per_point = whole.width() as f32 / page.width.max(1.);
    let size = (
        page.width.round(),
        (whole.height() as f32 / per_point).round(),
    );
    let kind = match page.part {
        true => Kind::Part,
        false => Kind::of_width(size.0),
    };
    let mut ready = ready(&page.name, kind, size, page.png, whole)?;
    ready.style = page.style;
    // A page that is its own address (`data:`) has none to go back to.
    ready.frame.from = where_from(&page.address);
    ready.real = page.real.map(|mut real| {
        real.address = ready.frame.from.clone().unwrap_or_default();
        real.style = ready.style.clone();
        real
    });
    Ok(ready)
}

/// Where a page is, for the board to say and to go back to: the site and the path. What comes
/// after them, and a name or a password before, can be a key to the page itself, and a board is
/// kept, copied and handed on.
pub(super) fn where_from(address: &str) -> Option<String> {
    let (scheme, rest) = address.split_once("://")?;
    if !["http", "https"]
        .iter()
        .any(|s| scheme.eq_ignore_ascii_case(s))
    {
        return None;
    }
    let rest = rest.split(['?', '#']).next()?;
    let (host, path) = rest.split_at(rest.find(['/', '\\']).unwrap_or(rest.len()));
    let host = host.rsplit('@').next().filter(|h| !h.is_empty())?;
    Some(format!("{scheme}://{host}{path}")).filter(|a| a.len() <= ADDRESS)
}

/// A picture, turned as its file says it should be (a phone's photo), and whether it was.
fn decoded(bytes: &[u8]) -> anyhow::Result<(RgbaImage, bool)> {
    use image::ImageDecoder as _;
    let not = || anyhow::anyhow!("it isn’t a picture Trek can read.");
    let reader = || {
        image::ImageReader::new(std::io::Cursor::new(bytes))
            .with_guessed_format()
            .map_err(|_| not())
    };
    let (w, h) = reader()?.into_dimensions().map_err(|_| not())?;
    anyhow::ensure!(
        w as u64 * h as u64 <= designs::PIXEL_CAP,
        "the picture is too large."
    );
    let mut decoder = reader()?.into_decoder().map_err(|_| not())?;
    let turn = (decoder.orientation()).unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut whole = image::DynamicImage::from_decoder(decoder).map_err(|_| not())?;
    whole.apply_orientation(turn);
    let turned = turn != image::metadata::Orientation::NoTransforms;
    Ok((whole.into_rgba8(), turned))
}

pub(super) fn ready(
    name: &str,
    kind: Kind,
    size: (f32, f32),
    bytes: Vec<u8>,
    whole: RgbaImage,
) -> anyhow::Result<Ready> {
    let png = |pixels: &RgbaImage| -> anyhow::Result<Vec<u8>> {
        let mut out = std::io::Cursor::new(vec![]);
        pixels.write_to(&mut out, image::ImageFormat::Png)?;
        Ok(out.into_inner())
    };
    let small = png(&pics::small_of(&whole))?;
    let base = match image::guess_format(&bytes) {
        Ok(image::ImageFormat::Png) => bytes,
        _ => png(&whole)?,
    };
    pics::free(whole.into_raw());
    let id = uuid::Uuid::now_v7().simple().to_string();
    let name: String = name.chars().take(NAME * 4).collect();
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let name: String = name.chars().take(NAME).collect();
    // A sliver is at least a point either way: a board with less isn't opened.
    let size = (size.0.max(1.), size.1.max(1.));
    let name = if name.is_empty() { "Untitled" } else { &name };
    let mut frame = Frame::new(id, name, kind, size);
    frame.added = chrono::Utc::now().timestamp_millis();
    Ok(Ready {
        frame,
        base,
        small,
        style: None,
        real: None,
    })
}

/// How many pixels a point of this picture is: 2 for a Retina screenshot, which says so in its
/// PNG (`pHYs`, 144 to the inch), else 1.
fn pixels_per_point(bytes: &[u8]) -> f32 {
    let Some(mut rest) = bytes.strip_prefix(b"\x89PNG\r\n\x1a\n") else {
        return 1.;
    };
    while let Some((head, after)) = rest.split_at_checked(8) {
        let len = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
        match &head[4..] {
            b"pHYs" if len == 9 && after.len() >= 9 => {
                let per_metre = u32::from_be_bytes([after[0], after[1], after[2], after[3]]);
                // 72 to the inch is 2835 to the metre.
                let k = (per_metre as f32 / 2835.).round();
                return if after[8] == 1 { k.clamp(1., 4.) } else { 1. };
            }
            b"IDAT" | b"IEND" => break,
            _ => {}
        }
        let Some((_, next)) = len.checked_add(4).and_then(|n| after.split_at_checked(n)) else {
            break;
        };
        rest = next;
    }
    1.
}

#[cfg(test)]
mod tests {
    // Named, not `super::*`: that would bring GPUI's `test` attribute over the standard one.
    use super::{Page, Source, page_frame, picture, pixels_per_point};
    use image::RgbaImage;
    use trek_core::designs::Kind;

    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut out = std::io::Cursor::new(vec![]);
        RgbaImage::new(w, h)
            .write_to(&mut out, image::ImageFormat::Png)
            .unwrap();
        out.into_inner()
    }

    /// The same PNG saying it has `per_metre` pixels to the metre.
    fn with_density(png: &[u8], per_metre: u32) -> Vec<u8> {
        let mut out = png[..33].to_vec();
        out.extend(9u32.to_be_bytes());
        out.extend(b"pHYs");
        out.extend(per_metre.to_be_bytes());
        out.extend(per_metre.to_be_bytes());
        out.push(1);
        out.extend([0; 4]);
        out.extend(&png[33..]);
        out
    }

    #[test]
    fn a_retina_screenshot_is_as_large_as_it_was_on_screen() {
        assert_eq!(pixels_per_point(&png(4, 4)), 1.);
        assert_eq!(pixels_per_point(&with_density(&png(4, 4), 5669)), 2.);
        assert_eq!(pixels_per_point(&with_density(&png(4, 4), 2835)), 1.);
        assert_eq!(pixels_per_point(&with_density(&png(4, 4), u32::MAX)), 4.);
        assert_eq!(
            pixels_per_point(b"\x89PNG\r\n\x1a\n\xff\xff\xff\xffpHYs"),
            1.
        );
        assert_eq!(pixels_per_point(b"GIF89a"), 1.);
    }

    #[test]
    fn a_page_keeps_its_size_its_address_and_its_kind() {
        let page = |width, part| Page {
            name: "  Book a\n time ".into(),
            address: "https://ann:pass@example.com/book?key=abc123&d=1#code=9".into(),
            png: png(780, 1688),
            width,
            part,
            style: None,
            real: None,
        };
        let got = page_frame(page(390., false)).unwrap().frame;
        assert_eq!((got.w, got.h, got.kind), (390., 844., Kind::Phone));
        assert_eq!(got.name, "Book a time");
        assert_eq!(got.from.as_deref(), Some("https://example.com/book"));
        assert_eq!(page_frame(page(390., true)).unwrap().frame.kind, Kind::Part);
    }

    #[test]
    fn a_sliver_and_a_page_that_says_too_much_leave_a_board_that_opens() {
        let sliver = picture(Source::Bytes(with_density(&png(1, 40), 5669))).unwrap();
        assert_eq!((sliver.frame.w, sliver.frame.h), (1., 20.));
        let page = |address: String| Page {
            name: "long ".repeat(100_000),
            address,
            png: png(780, 1688),
            width: 390.,
            part: false,
            style: None,
            real: None,
        };
        let got = page_frame(page(format!("data:text/html,{}", "x".repeat(50)))).unwrap();
        assert!(got.frame.name.chars().count() <= 120);
        assert_eq!(got.frame.from, None);
        let long = format!("https://example.com/{}", "x".repeat(5000));
        assert_eq!(page_frame(page(long)).unwrap().frame.from, None);
    }

    #[test]
    fn what_isnt_a_picture_says_so() {
        let why = picture(Source::Bytes(b"hello".to_vec())).err().unwrap();
        assert_eq!(why.to_string(), "it isn’t a picture Trek can read.");
        assert!(picture(Source::File("/nowhere/at-all.png".into())).is_err());
    }
}
