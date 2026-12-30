//! The board's style (`trek_core::designs::style`): learned by itself from the first page that
//! comes in or is drawn, and given to every agent that works on the board, in words and as a
//! picture in the product's own type.

use super::DesignsView;
use super::{live, said_by};
use crate::scale::{height, radius, space, text, to_rems};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::{StyledExt as _, h_flex};
use gpui_kit::*;
use std::path::PathBuf;
use std::rc::Rc;
use trek_core::designs::page::Files;
use trek_core::designs::style::{self, Learned, Measured, SHEET_WIDTH};
use trek_i18n::Said;

/// How tall the window is that the sheet is first laid out in: less than any sheet is.
const SHEET_TALL: f32 = 200.;
/// The picture out of a page Trek has no files of is given to the sheet by this name.
const TAKEN: &str = "taken.png";
/// The box at the foot of a page.
const BOX_WIDE: f32 = 680.;
const BOX_BESIDE: f32 = 16.;

#[derive(Default)]
pub(super) struct Style {
    pub learned: Option<Learned>,
    /// As it's kept in the board's folder.
    on_disk: Option<Learned>,
    /// It's being learned, or its picture made.
    pub making: Option<Task<()>>,
}

impl Style {
    /// Keep it in the board's folder `dir` now, if it isn't. Its picture is made again when the
    /// board is next opened.
    pub fn flush(&mut self, dir: &std::path::Path) -> std::io::Result<()> {
        if let Some(learned) = self
            .learned
            .as_ref()
            .filter(|l| self.on_disk.as_ref() != Some(l))
        {
            learned.keep(dir)?;
            self.on_disk = Some(learned.clone());
            let _ = std::fs::remove_file(style::picture(dir));
        }
        Ok(())
    }
}

/// A PNG's pixels.
fn read(path: PathBuf) -> anyhow::Result<image::RgbaImage> {
    let picture = image::ImageReader::open(path)?.with_guessed_format()?;
    Ok(picture.decode()?.into_rgba8())
}

/// The files the sheet of `learned` is drawn with, in the board's folder `dir`: the learned
/// page's own, or, where the board has only its picture, the largest image cut out of that.
fn files(dir: &std::path::Path, learned: &mut Learned, page: bool, wide: f32) -> Files {
    if page && let Ok(files) = Files::kept(dir, &learned.frame) {
        return files.with(
            trek_core::designs::page::ENTRY,
            learned.sheet().into_bytes(),
        );
    }
    let mut cut = None;
    if let Some(at) = &mut learned.measured.image {
        at.file.clear();
        let whole = read(trek_core::designs::base(dir, &learned.frame));
        if let Ok(whole) = whole {
            let k = whole.width() as f32 / wide.max(1.);
            let [x, y, w, h] = [at.x, at.y, at.w, at.h].map(|v| (v.max(0.) * k).round() as u32);
            let (w, h) = (
                w.min(whole.width().saturating_sub(x)),
                h.min(whole.height().saturating_sub(y)),
            );
            let mut png = std::io::Cursor::new(vec![]);
            if w > 0
                && h > 0
                && (image::imageops::crop_imm(&whole, x, y, w, h).to_image())
                    .write_to(&mut png, image::ImageFormat::Png)
                    .is_ok()
            {
                at.file = TAKEN.into();
                cut = Some(png.into_inner());
            }
        }
    }
    let files = Files::only(learned.sheet());
    match cut {
        Some(png) => files.with(TAKEN, png),
        None => files,
    }
}

impl DesignsView {
    /// The open board's style, from its folder.
    pub(super) fn read_style(&mut self, cx: &mut Context<Self>) {
        self.style.learned = None;
        self.style.on_disk = None;
        let Some(dir) = self.kept.as_ref().map(|k| k.dir.clone()) else {
            return;
        };
        self.style.making = Some(cx.spawn(async move |this, cx| {
            let read = cx.background_spawn(async move {
                let learned = Learned::kept(&dir)?;
                Some((learned, style::picture(&dir).is_file()))
            });
            let read = read.await;
            let _ = this.update(cx, |this, cx| {
                this.style.making = None;
                let Some((learned, pictured)) = read else {
                    return;
                };
                this.style.on_disk = Some(learned.clone());
                this.style.learned = Some(learned);
                if !pictured {
                    this.draw_style(cx);
                }
                cx.notify();
            });
        }));
    }

    /// A frame that came in goes on the board. The first whole page a board gets, its style is
    /// learned from.
    pub(super) fn add_learned(
        &mut self,
        frame: trek_core::designs::Frame,
        measured: Option<Measured>,
        cx: &mut Context<Self>,
    ) {
        let (id, name) = (frame.id.clone(), frame.name.clone());
        self.add(frame, cx);
        if let Some(measured) = measured {
            self.learned_from(&id, &name, measured, cx);
        }
    }

    /// The board's style is that of the page `id`, called `name`, if it has none yet.
    pub(super) fn learned_from(
        &mut self,
        id: &str,
        name: &str,
        measured: Measured,
        cx: &mut Context<Self>,
    ) {
        if self.style.learned.is_none() {
            self.style.learned = Some(Learned::new(id, name, measured));
            self.draw_style(cx);
        }
    }

    /// Have the style kept, and its picture made again from its words.
    fn draw_style(&mut self, cx: &mut Context<Self>) {
        let (Some(kept), Some(learned)) = (&self.kept, &self.style.learned) else {
            return;
        };
        let (dir, mut learned) = (kept.dir.clone(), learned.clone());
        let all = kept.board.frames.iter().chain(&kept.board.archived);
        let of = all.into_iter().find(|f| f.id == learned.frame);
        // Its page may have been changed since: what it was learned from is still in its folder.
        let folder = dir.join("frames").join(&learned.frame);
        let page = folder.join(trek_core::designs::page::ENTRY).is_file();
        let wide = of.map_or(1., |f| f.w);
        let workspace = self.workspace.clone();
        let kept = learned.clone();
        self.style.making = Some(cx.spawn(async move |this, cx| {
            let drawn = async {
                let files = cx
                    .background_spawn({
                        let dir = dir.clone();
                        async move {
                            learned.keep(&dir)?;
                            anyhow::Ok(files(&dir, &mut learned, page, wide))
                        }
                    })
                    .await
                    .map_err(|e| said_by(&e))?;
                let _ = this.update(cx, |this, _| this.style.on_disk = Some(kept));
                let window = live::window(&workspace, cx)?;
                let size = (SHEET_WIDTH, SHEET_TALL);
                let asks = live::Asks::default();
                let still = live::still(Rc::new(files), size, asks, window, cx).await?;
                let keep = cx.background_spawn(async move {
                    let mut png = std::io::Cursor::new(vec![]);
                    (still.pixels.write_to(&mut png, image::ImageFormat::Png))
                        .map_err(anyhow::Error::from)?;
                    style::keep_picture(&dir, &png.into_inner())?;
                    anyhow::Ok(())
                });
                keep.await.map_err(|e| said_by(&e))
            };
            let drawn = drawn.await;
            let _ = this.update(cx, |this, _| {
                this.style.making = None;
                if let Err(why) = drawn {
                    tracing::warn!("the style’s picture: {why}");
                }
            });
        }));
    }

    /// Learn the style from the page `id`, which an agent drew, if the board has none yet.
    pub(super) fn learn_from(&mut self, id: &str, cx: &mut Context<Self>) {
        let page = self.frame(id).filter(|f| f.page);
        let Some((name, wide)) = page.map(|f| (f.name.clone(), f.w)) else {
            return;
        };
        if self.style.learned.is_some() || self.style.making.is_some() {
            return;
        }
        let id = id.to_string();
        let Some(dir) = self.kept.as_ref().map(|k| k.dir.clone()) else {
            return;
        };
        let workspace = self.workspace.clone();
        self.style.making = Some(cx.spawn(async move |this, cx| {
            let learned = async {
                let files = cx.background_spawn({
                    let (id, dir) = (id.clone(), dir.clone());
                    async move { Files::kept(&dir, &id) }
                });
                let files = Rc::new(files.await.map_err(|e| said_by(&e))?);
                let window = live::window(&workspace, cx)?;
                let asks = live::Asks {
                    style: true,
                    ..live::Asks::default()
                };
                let still = live::still(files, (wide, live::TALL), asks, window, cx).await?;
                still
                    .style
                    .ok_or_else(|| Said::from("it doesn’t say how it looks."))
            };
            let learned = learned.await;
            let _ = this.update(cx, |this, cx| {
                this.style.making = None;
                // Another board may be open by now, or have come by a style some other way.
                let here = this.kept.as_ref().is_some_and(|k| k.dir == dir);
                match learned {
                    Ok(measured) if here && this.style.learned.is_none() => {
                        this.style.learned = Some(Learned::new(&id, &name, measured));
                        this.draw_style(cx);
                    }
                    Ok(_) => {}
                    Err(why) => tracing::warn!("{id}’s style: {why}"),
                }
            });
        }));
        cx.notify();
    }

    /// Undo or redo of a step the style changed in.
    pub(super) fn style_was(&mut self, was: Option<Learned>, cx: &mut Context<Self>) {
        // From before it had one: what was learned since stays.
        if was.is_some() && was != self.style.learned {
            self.style.learned = was;
            self.draw_style(cx);
        }
    }

    /// The box that floats at the foot of a board's pages: what this moment is about, what can
    /// be done beside it, and at its right end the way on.
    pub(super) fn say_box(
        &self,
        first: AnyElement,
        left: Vec<AnyElement>,
        right: Vec<AnyElement>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.floating(cx)
            .id("designs-box")
            .test_support()
            .w(px(BOX_WIDE.min(self.room.0 - 2. * BOX_BESIDE)))
            .p(px(space::L))
            .pb(px(space::M))
            .child(
                h_flex()
                    .min_h(px(height::REGULAR))
                    .px(px(space::HAIR))
                    .child(first),
            )
            .child(
                h_flex()
                    .min_h(px(height::REGULAR))
                    .items_end()
                    // A quiet control's words stand under the line's own.
                    .ml(px(space::HAIR - space::M))
                    .gap(px(space::HAIR))
                    // What's narrow takes a second line, and the way on stays in the box.
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .flex_wrap()
                            .gap(px(space::HAIR))
                            .children(left),
                    )
                    .child(
                        h_flex()
                            .flex_none()
                            .h(px(height::REGULAR))
                            .gap(px(space::HAIR))
                            .children(right),
                    ),
            )
            .into_any_element()
    }

    /// The one main button a moment has, its key inside it.
    pub(super) fn main_button(
        &self,
        id: &'static str,
        words: &str,
        key: &str,
        act: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let hover = theme.primary_hover;
        h_flex()
            .id(id)
            .test_support()
            .role(accesskit::Role::Button)
            .aria_label(words.to_string())
            .flex_none()
            .h(px(height::SMALL))
            .px(px(space::M))
            .gap(px(space::S))
            .rounded(px(crate::fluent::control(radius::BUTTON)))
            .bg(theme.primary)
            .text_color(theme.primary_foreground)
            .text_size(to_rems(text::LABEL))
            .font_medium()
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .child(words.to_string())
            .child(
                div()
                    .font_normal()
                    .opacity(0.78)
                    .child(crate::keys::shared(key)),
            )
            .on_click(cx.listener(move |this, _, window, cx| act(this, window, cx)))
            .into_any_element()
    }
}
