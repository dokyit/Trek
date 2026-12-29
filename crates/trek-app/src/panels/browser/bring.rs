//! A picture of the page in front for a board of screens (`crate::designs`): what's in view, the
//! whole page, or one part of it the user clicks. Always the user's own act, from the board:
//! no agent and no page can ask for one.
//!
//! The page is drawn by its own engine at the screen's sharpness, so a board has it as it is.
//! A whole page is scrolled through and put together. What's fixed to the window would be there
//! once per screenful, so a header is in the first only and a bar at the foot in the last; the
//! page is put back as it was after. It has no scrollbars meanwhile: a picture of the view has them
//! wherever they take room of their own.

use super::{BrowserPanel, agent, agent_core, isolated};
use crate::designs::Page;
use gpui_kit::*;
use image::RgbaImage;
use serde_json::Value;
use std::time::Duration;
use trek_core::designs::real::{REAL_JS, Real};
use trek_core::designs::still::{BARE_JS, FINISH_JS, UNBARE_JS};
use trek_core::designs::style::{LEARN_JS, Measured};

/// How much of the page to bring in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Take {
    InView,
    Whole,
    /// The part the user clicks next.
    Part,
}

/// A page is taken this many points long at most: about twelve screenfuls.
const LONGEST: f64 = 12_000.;
/// A page draws itself in after a scroll (pictures loaded as they come into view).
const SETTLES: Duration = Duration::from_millis(220);
/// A frame or two.
const DRAWS: Duration = Duration::from_millis(50);
/// How long a page has to answer or draw.
const ANSWERS: Duration = Duration::from_secs(8);

const STATE_JS: &str = "(() => JSON.stringify({ w: innerWidth, h: innerHeight, x: scrollX, y: scrollY, \
    long: Math.max(document.documentElement.scrollHeight, document.body ? document.body.scrollHeight : 0), \
    sharp: devicePixelRatio, title: document.title.slice(0, 300) }))()";

/// Set the page up for a screenful of it: what's fixed to the window hidden, but for what sits in
/// its upper half in the first and in its lower half in the last. What sticks as it's scrolled
/// past stays in its own place. Each part's own style is remembered, for `SHOW_JS`. Answers how
/// far down the view what's fixed at its foot begins.
const FIXED_JS: &str = "((first, last) => { const kept = globalThis.__trekKept ||= new Map(); let foot = innerHeight; \
    const set = (el, was, prop, value) => { \
      if (!(prop in was)) was[prop] = [el.style.getPropertyValue(prop), el.style.getPropertyPriority(prop)]; \
      el.style.setProperty(prop, value, 'important'); }; \
    for (const el of document.querySelectorAll('body *')) { \
      const known = kept.get(el), at = known ? known.at : getComputedStyle(el).position; \
      if (at !== 'fixed' && at !== 'sticky') continue; \
      const box = el.getBoundingClientRect(), part = known || { at, was: {}, low: box.top >= innerHeight / 2 }; \
      kept.set(el, part); \
      if (at === 'sticky') { set(el, part.was, 'position', 'relative'); \
        for (const side of ['top', 'right', 'bottom', 'left']) set(el, part.was, side, 'auto'); continue; } \
      const shown = part.low ? last : first; \
      if (shown) { const was = part.was.visibility; if (was) { el.style.setProperty('visibility', was[0], was[1]); delete part.was.visibility; } \
        if (part.low && box.height && getComputedStyle(el).visibility !== 'hidden') foot = Math.min(foot, box.top); } \
      else set(el, part.was, 'visibility', 'hidden'); } \
    return JSON.stringify({ foot }); })";

const SHOW_JS: &str = "(() => { for (const [el, { was }] of globalThis.__trekKept || []) \
      for (const prop in was) { el.style.removeProperty(prop); if (was[prop][0]) el.style.setProperty(prop, ...was[prop]); } \
    delete globalThis.__trekKept; return JSON.stringify({ ok: true }); })()";

fn scroll_js(x: f64, y: f64) -> String {
    format!(
        "(() => {{ scrollTo({{ left: {x}, top: {y}, behavior: 'instant' }}); \
         return JSON.stringify({{ y: scrollY }}); }})()"
    )
}

/// The page's answer as Trek reads it: a number it has any business giving, or `or`.
fn number(v: &Value, key: &str, or: f64) -> f64 {
    v[key]
        .as_f64()
        .filter(|n| n.is_finite() && *n >= 0. && *n < 1e7)
        .unwrap_or(or)
}

/// The rectangle `part` (x, y, w, h in the page's points) of a picture of the view, which is
/// `wide` points wide. None when nothing of it is in view.
pub(super) fn crop(picture: &RgbaImage, wide: f64, part: [f64; 4]) -> Option<RgbaImage> {
    let k = picture.width() as f64 / wide.max(1.);
    let [x, y, w, h] = part;
    let edge = |v: f64, most: u32| (v * k).round().clamp(0., most as f64) as u32;
    let (x0, x1) = (edge(x, picture.width()), edge(x + w, picture.width()));
    let (y0, y1) = (edge(y, picture.height()), edge(y + h, picture.height()));
    (x1 > x0 && y1 > y0)
        .then(|| image::imageops::crop_imm(picture, x0, y0, x1 - x0, y1 - y0).to_image())
}

/// A whole page as it's put together, in the pictures' own rows of pixels. A view is seldom a whole
/// number of points tall on a display of 125 %, so each piece goes by where the page says it is
/// and by how tall its picture turned out, and never by the points between two of them.
struct Pieces {
    all: RgbaImage,
    /// Rows that are there, from the top.
    done: u32,
    /// Pixels a point.
    k: f64,
    /// How far down the last piece begins, in points.
    end: f64,
}

impl Pieces {
    /// Of a page `long` points long and `wide` points wide, which looks like `first` in view. The
    /// page says how `sharp` it is.
    fn of(first: &RgbaImage, wide: f64, long: f64, sharp: f64) -> Pieces {
        // The width is rounded to whole points, which over a long page comes to a few rows.
        let near = (sharp * wide - first.width() as f64).abs() <= sharp + 1.;
        let k = if near {
            sharp
        } else {
            first.width() as f64 / wide
        };
        Pieces {
            all: RgbaImage::new(first.width(), (long * k).round() as u32),
            done: 0,
            k,
            end: (long - first.height() as f64 / k).max(0.),
        }
    }

    /// How far down the next piece is asked for, and whether it's the last. It begins where the one
    /// before it ends or a little over it, on a point that's a whole row: between two, a page may be
    /// drawn from either.
    fn next(&self) -> (f64, bool) {
        let from = (self.done as f64 / self.k).floor();
        let whole = |y: &f64| ((y * self.k) - (y * self.k).round()).abs() < 0.01;
        let back = (0..40).map(|n| from - n as f64).take_while(|y| *y >= 0.);
        let y = back.into_iter().find(whole).unwrap_or(from);
        match y < self.end {
            true => (y, false),
            false => (self.end, true),
        }
    }

    /// `shot` is the view `at` points down, with something fixed at its foot from `foot` points on:
    /// its rows that aren't there yet, and that foot, which may be taller than those. False: it
    /// has none.
    fn put(&mut self, shot: &RgbaImage, at: f64, foot: f64) -> bool {
        let top = (at * self.k).round() as u32;
        if top + shot.height() <= self.done {
            return false;
        }
        let from = (self.done.saturating_sub(top)).min((foot * self.k) as u32);
        let rows = shot.height().saturating_sub(from);
        let rows = image::imageops::crop_imm(shot, 0, from, shot.width(), rows);
        image::imageops::replace(&mut self.all, &*rows, 0, (top + from) as i64);
        self.done = top + shot.height();
        true
    }

    /// The page, as far as there is any.
    fn whole(self) -> RgbaImage {
        let rows = self.done.min(self.all.height());
        match rows == self.all.height() {
            true => self.all,
            false => image::imageops::crop_imm(&self.all, 0, 0, self.all.width(), rows).to_image(),
        }
    }
}

/// Whichever tab was in front when it began: another one coming forward ends it.
struct Taking<'a> {
    this: WeakEntity<BrowserPanel>,
    cx: &'a mut AsyncApp,
    tab: u64,
}

const MOVED: &str = "Another page came to the front meanwhile.";
const SILENT: &str = "The page didn’t answer. It may still be loading.";

impl Taking<'_> {
    async fn sleep(&self, time: Duration) {
        self.cx.background_executor().timer(time).await;
    }

    async fn within<T: Send + 'static>(&self, rx: async_channel::Receiver<T>) -> Result<T, String> {
        let (tx, first) = async_channel::bounded::<Option<T>>(1);
        let time = self.cx.background_executor().timer(ANSWERS);
        let answered = tx.clone();
        let wait = self.cx.background_spawn(async move {
            if let Ok(answer) = rx.recv().await {
                let _ = answered.try_send(Some(answer));
            }
        });
        let limit = self.cx.background_spawn(async move {
            time.await;
            let _ = tx.try_send(None);
        });
        let answer = first.recv().await.ok().flatten();
        // Whichever is still waiting ends with them.
        drop((wait, limit));
        answer.ok_or_else(|| SILENT.into())
    }

    /// Run `js` in Trek's own world of the page, which has to be in front.
    async fn js(&mut self, js: &str) -> Result<Value, String> {
        self.js_in(js, true).await
    }

    async fn js_in(&mut self, js: &str, in_front: bool) -> Result<Value, String> {
        let (tx, rx) = async_channel::bounded::<String>(1);
        let tab = self.tab;
        self.this
            .update(self.cx, |p, cx| {
                if in_front && p.active != tab {
                    return Err(MOVED.into());
                }
                let tab = p.tabs.iter().find(|t| t.id == tab).ok_or(MOVED)?;
                let done: isolated::Done = Box::new(move |answer| {
                    let _ = tx.try_send(answer);
                });
                isolated::eval(tab.view.read(cx).raw(), js, js, None, done)
            })
            .map_err(|_| MOVED.to_string())??;
        agent_core::answer(&self.within(rx).await?)
    }

    async fn picture(&mut self) -> Result<RgbaImage, String> {
        let tab = self.tab;
        let rx = self
            .this
            .update(self.cx, |p, cx| {
                let tab = p.active_tab().filter(|t| t.id == tab).ok_or(MOVED)?;
                let view = tab.view.read(cx);
                match p.visible && view.visible() {
                    true => Ok(agent::page_picture(view.raw())),
                    false => Err("The page has to be on screen to be brought in."),
                }
            })
            .map_err(|_| MOVED.to_string())??;
        let bytes = self.within(rx).await??;
        self.cx
            .background_spawn(async move {
                image::load_from_memory(&bytes)
                    .map(|i| i.into_rgba8())
                    .map_err(|e| format!("The page’s picture couldn’t be read: {e}"))
            })
            .await
    }

    async fn whole(&mut self, state: &Value, first: RgbaImage) -> Result<RgbaImage, String> {
        let (w, h) = (
            number(state, "w", 1.).max(1.),
            number(state, "h", 1.).max(1.),
        );
        let long = number(state, "long", h).min(LONGEST).max(h);
        if long <= h + 1. {
            return Ok(first);
        }
        let sharp = number(state, "sharp", 1.);
        let all = self.screenfuls(Pieces::of(&first, w, long, sharp)).await;
        // Whatever came of it, the page is as it was, in front or not.
        let _ = self.js_in(SHOW_JS, false).await;
        all
    }

    /// The page from its top to its end, a view of it at a time.
    async fn screenfuls(&mut self, mut pieces: Pieces) -> Result<RgbaImage, String> {
        loop {
            let ((y, last), first) = (pieces.next(), pieces.done == 0);
            let at = self.js(&scroll_js(0., y)).await?;
            let at = number(&at, "y", y);
            let set = self.js(&format!("{FIXED_JS}({first}, {last})")).await?;
            self.sleep(SETTLES).await;
            // What comes in as it's reached has arrived.
            self.js(FINISH_JS).await?;
            self.sleep(DRAWS).await;
            let shot = self.picture().await?;
            let foot = number(&set, "foot", f64::MAX);
            // One that doesn't scroll as far as it said is there as far as it does.
            if !pieces.put(&shot, at, foot) || last {
                return Ok(pieces.whole());
            }
        }
    }
}

impl BrowserPanel {
    /// Take the page in front, `take` of it: what comes of it is on the receiver. `Part` waits
    /// for the user to click one, and says nothing if they leave it.
    pub fn bring(
        &mut self,
        take: Take,
        cx: &mut Context<Self>,
    ) -> async_channel::Receiver<Result<Page, String>> {
        let (tx, rx) = async_channel::bounded(1);
        let page = (self.active_tab()).filter(|t| !t.page.url.starts_with("trek://"));
        let Some(id) = page.map(|t| t.id) else {
            let _ = tx.try_send(Err("Open a page in the Browser first.".into()));
            return rx;
        };
        if self.taking {
            // Two at once would scroll it from under each other.
            let _ = tx.try_send(Err("The page is still being taken.".into()));
            return rx;
        }
        self.stop_picking(cx);
        if take == Take::Part {
            self.toggle_picking(cx);
            self.part_wanted = self.picking.then_some(tx);
            return rx;
        }
        self.take_page(id, take, None, tx, cx);
        rx
    }

    /// No part is wanted after all.
    pub fn leave_part(&mut self, cx: &mut Context<Self>) {
        if self.part_wanted.is_some() {
            self.stop_picking(cx);
            cx.notify();
        }
    }

    /// The part the user clicked while one was wanted for a board, as the picker gave it. False:
    /// none was wanted, and it's the composer's.
    pub(super) fn part_picked(&mut self, id: u64, msg: &Value, cx: &mut Context<Self>) -> bool {
        let Some(tx) = self.part_wanted.take() else {
            return false;
        };
        let side = |key| number(&msg["at"], key, 0.);
        // Off the top or the left of the view a side is below nought, which `number` won't have.
        let from = |key: &str| (msg["at"][key].as_f64()).filter(|n| n.is_finite());
        let part = [
            from("x").unwrap_or(0.),
            from("y").unwrap_or(0.),
            side("w"),
            side("h"),
        ];
        let name = msg["text"].as_str().unwrap_or_default();
        let name: String = name.chars().take(40).collect();
        self.take_page(id, Take::Part, Some((part, name)), tx, cx);
        true
    }

    fn take_page(
        &mut self,
        tab: u64,
        take: Take,
        part: Option<([f64; 4], String)>,
        tx: async_channel::Sender<Result<Page, String>>,
        cx: &mut Context<Self>,
    ) {
        self.taking = true;
        let task = cx.spawn(async move |this, cx| {
            let mut taking = Taking {
                this: this.clone(),
                cx,
                tab,
            };
            // A part is where the user clicked it: nothing may move for that one.
            let bares = take != Take::Part;
            let was = match bares {
                true => taking.js(BARE_JS).await.ok(),
                false => None,
            };
            let taken = async {
                if bares {
                    taking.sleep(DRAWS).await;
                }
                let state = taking.js(STATE_JS).await?;
                let wide = number(&state, "w", 1.).max(1.);
                // As it stands, before it's scrolled. One that won't say is brought in all the same.
                let style = match take {
                    Take::Part => None,
                    _ => (taking.js(LEARN_JS).await.ok())
                        .and_then(|said| Measured::read(&said.to_string())),
                };
                let first = taking.picture().await?;
                let k = first.width() as f64 / wide;
                let picture = match (take, &part) {
                    (Take::Whole, _) => taking.whole(&state, first).await?,
                    (_, Some((part, _))) => {
                        crop(&first, wide, *part).ok_or("That part isn’t in view.")?
                    }
                    _ => first,
                };
                // Once it was scrolled through, as pictures come when they're scrolled to.
                let real = match take {
                    Take::Part => None,
                    _ => (taking.js(REAL_JS).await.ok())
                        .and_then(|said| Real::read(&said.to_string()))
                        .map(Box::new),
                };
                let title = state["title"].as_str().unwrap_or_default().to_string();
                let address = this
                    .update(taking.cx, |p, cx| {
                        let tab = p.tabs.iter().find(|t| t.id == tab)?;
                        // The address is the view's, not anything the page says.
                        super::native::address(tab.view.read(cx).raw())
                    })
                    .ok()
                    .flatten()
                    .unwrap_or_default();
                let name = match part {
                    Some((_, name)) if !name.trim().is_empty() => name,
                    _ => title,
                };
                let width = (picture.width() as f64 / k) as f32;
                let png = taking
                    .cx
                    .background_spawn(async move {
                        let mut out = std::io::Cursor::new(vec![]);
                        picture
                            .write_to(&mut out, image::ImageFormat::Png)
                            .map(|()| out.into_inner())
                            .map_err(|e| e.to_string())
                    })
                    .await?;
                Ok(Page {
                    name,
                    address,
                    png,
                    width,
                    part: take == Take::Part,
                    style,
                    real,
                })
            }
            .await;
            // Whatever came of it, the page is as it was, in front or not.
            if bares {
                let _ = taking.js_in(UNBARE_JS, false).await;
                if let Some(was) = was.filter(|_| take == Take::Whole) {
                    let (x, y) = (number(&was, "x", 0.), number(&was, "y", 0.));
                    let _ = taking.js_in(&scroll_js(x, y), false).await;
                }
            }
            let _ = this.update(cx, |p, _| p.taking = false);
            let _ = tx.try_send(taken);
        });
        self._tasks.retain(|t| !t.is_ready());
        self._tasks.push(task);
    }
}

#[cfg(test)]
mod tests {
    // Named, not `super::*`: that would bring GPUI's `test` attribute over the standard one.
    use super::{Pieces, crop, number};
    use image::{Rgba, RgbaImage};

    #[test]
    fn a_part_is_cut_out_at_the_pictures_own_sharpness() {
        let picture = RgbaImage::from_fn(800, 600, |x, y| image::Rgba([x as u8, y as u8, 0, 255]));
        // The view is 400 points wide, so two pixels a point.
        let part = crop(&picture, 400., [10., 20., 30., 40.]).unwrap();
        assert_eq!(part.dimensions(), (60, 80));
        assert_eq!(part.get_pixel(0, 0).0[..2], [20, 40]);
        // What reaches out of view is cut at its edge.
        let edge = crop(&picture, 400., [-10., 280., 30., 900.]).unwrap();
        assert_eq!(edge.dimensions(), (40, 40));
        assert!(crop(&picture, 400., [500., 0., 10., 10.]).is_none());
    }

    #[test]
    fn a_page_cant_give_a_size_that_isnt_one() {
        let v = serde_json::json!({ "a": -4, "b": 1e300, "c": "12", "d": 700 });
        assert_eq!(number(&v, "a", 1.), 1.);
        assert_eq!(number(&v, "b", 1.), 1.);
        assert_eq!(number(&v, "c", 1.), 1.);
        assert_eq!(number(&v, "d", 1.), 700.);
    }

    /// A page whose every row of pixels is its own, looked at as an engine does on a display of
    /// `k`: `tall` rows at a time, scrolled by whole rows. Its answers are in points.
    fn put_together(k: f64, tall: u32, rows: u32, snaps: bool) -> RgbaImage {
        let row = |y: u32| Rgba([(y >> 8) as u8, y as u8, 7, 255]);
        let view = |top: u32| RgbaImage::from_fn(5, tall, |_, y| row(top + y));
        // Points are whole where a page is asked how long and how wide it is.
        let long = (rows as f64 / k).round();
        let mut pieces = Pieces::of(&view(0), (5. / k).round(), long, k);
        for _ in 0..200 {
            let (y, last) = pieces.next();
            let top = ((y * k).round() as u32).min(rows - tall);
            let at = if snaps { top as f64 / k } else { y };
            if !pieces.put(&view(top), at, f64::MAX) || last {
                return pieces.whole();
            }
        }
        panic!("{k} {tall}: no end");
    }

    /// No row is missing, black or there twice, whatever a point comes to in pixels.
    #[test]
    fn a_whole_page_has_every_row_once() {
        for k in [1., 1.1, 1.25, 1.5, 1.75, 2., 2.25, 3.] {
            for tall in [831, 832, 833, 835, 1001, 1665] {
                for rows in [tall + 1, 2 * tall, 9_163, 10_497] {
                    let all = put_together(k, tall, rows, true);
                    let about = format!("{k} {tall} {rows}: {}", all.height());
                    assert!(all.height().abs_diff(rows) <= 2, "{about}");
                    for y in 0..all.height() {
                        let is = all.get_pixel(2, y).0;
                        assert_eq!(is, [(y >> 8) as u8, y as u8, 7, 255], "{about}, row {y}");
                    }
                }
            }
        }
        // One that says only what it was asked: every seam but the last is where a row begins.
        let all = put_together(1.25, 832, 9_160, false);
        for y in 0..all.height() {
            assert_eq!(all.get_pixel(2, y).0[..2], [(y >> 8) as u8, y as u8]);
        }
    }

    /// What's fixed at the foot is whole in the last piece, though that adds fewer rows; and a page
    /// that stops short is there as far as it goes.
    #[test]
    fn a_foot_is_whole_and_a_short_page_ends_where_it_does() {
        let of = |v: u8| RgbaImage::from_pixel(4, 100, Rgba([v, 0, 0, 255]));
        let mut pieces = Pieces::of(&of(1), 4., 110., 1.);
        assert!(pieces.put(&of(1), 0., f64::MAX));
        assert_eq!(pieces.next(), (10., true));
        assert!(pieces.put(&of(2), 10., 60.));
        let all = pieces.whole();
        assert_eq!(all.height(), 110);
        assert_eq!(
            (all.get_pixel(0, 69).0[0], all.get_pixel(0, 70).0[0]),
            (1, 2)
        );

        let mut pieces = Pieces::of(&of(1), 4., 900., 1.);
        assert!(pieces.put(&of(1), 0., f64::MAX));
        assert!(!pieces.put(&of(1), 0., f64::MAX));
        assert_eq!(pieces.whole().height(), 100);
    }
}
