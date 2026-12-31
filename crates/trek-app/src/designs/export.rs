//! ⌘E: the picked screens, or the whole board, taken off it (`trek_core::designs::export`): web
//! pages, pictures or a PDF where the person says, or one screen's picture or HTML on the
//! clipboard.

use super::chrome::Act;
use super::{DesignsView, MenuOf, said_by};
use gpui_kit::*;
use std::path::{Path, PathBuf};
use trek_core::designs::export::{self, File, Pdf, Sheet};
use trek_core::designs::{self, Frame, Kept, walk};
use trek_i18n::t;

/// What they become.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum As {
    Web,
    Picture,
    Pdf,
}

/// What of a screen goes on the clipboard.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Copied {
    Picture,
    Html,
}

/// More HTML than this is nothing to paste: it goes without its pictures.
const PASTED: usize = 4 << 20;

/// What was made, to be written where the person says.
enum Made {
    One(File),
    Folder(Vec<File>),
}

fn sheet(kept: &Kept, f: &Frame) -> anyhow::Result<Sheet> {
    let png = std::fs::read(designs::base(&kept.dir, &f.id))?;
    let mut ground = image::load_from_memory(&png)?.into_rgba8();
    // What's see-through is on white, as in a browser.
    for p in ground.pixels_mut().filter(|p| p.0[3] < 255) {
        let a = p.0[3] as u32;
        for c in &mut p.0[..3] {
            *c = ((*c as u32 * a + 255 * (255 - a)) / 255) as u8;
        }
    }
    let pixels = ground.dimensions();
    Ok(Sheet {
        name: f.name.clone(),
        size: (f.w, f.h),
        pixels,
        rgb: image::DynamicImage::ImageRgba8(ground)
            .into_rgb8()
            .into_raw(),
    })
}

/// `frames` of `kept` as files. `all`: what several of them are called together.
fn make(kept: &Kept, frames: &[Frame], as_: As, all: &str) -> anyhow::Result<Made> {
    let names = export::names(frames);
    let mut files = match as_ {
        As::Web => export::web(kept, frames)?,
        As::Picture => (frames.iter().zip(&names))
            .map(|(f, name)| {
                let png = std::fs::read(designs::base(&kept.dir, &f.id))?;
                anyhow::Ok((format!("{name}.png"), png))
            })
            .collect::<Result<_, _>>()?,
        As::Pdf => {
            let mut pdf = Pdf::default();
            for f in frames {
                pdf.add(sheet(kept, f)?)?;
            }
            let title = match frames {
                [one] => &one.name,
                _ => all,
            };
            vec![(format!("{}.pdf", export::called(title)), pdf.done(title))]
        }
    };
    Ok(match files.len() {
        1 => Made::One(files.remove(0)),
        _ => Made::Folder(files),
    })
}

/// Where files go unless the person says otherwise.
fn downloads() -> PathBuf {
    let home = trek_core::paths::home();
    let downloads = home.join("Downloads");
    if downloads.is_dir() { downloads } else { home }
}

impl DesignsView {
    /// The screens an export is of now, in the order they're read: the picked ones, or all.
    pub(super) fn to_export(&self) -> Vec<Frame> {
        let Some(kept) = &self.kept else {
            return vec![];
        };
        let board = &kept.board;
        let all = walk::reading(&board.frames);
        let mut ids = match self.export_all || self.picked.is_empty() {
            true => all,
            false => {
                let at = |id: &String| all.iter().position(|a| a == id);
                let mut ids = self.picked.clone();
                ids.sort_by_key(at);
                ids
            }
        };
        ids.retain(|id| !super::work::is_waiting(id));
        ids.iter().filter_map(|id| board.shown(id)).collect()
    }

    /// The export's menu, for what's picked or for the `whole` board.
    pub(super) fn ask_export(&mut self, whole: bool, cx: &mut Context<Self>) {
        self.export_all = whole;
        if self.to_export().is_empty() {
            return self.tell(t!("designs-export-nothing"), cx);
        }
        self.menu = None;
        self.toggle_menu(MenuOf::Export, cx);
        let of = self.export_of();
        self.say(t!("designs-export-of", what = of), cx);
    }

    /// What's to be exported, in words: one screen's name, or how many there are.
    pub(super) fn export_of(&self) -> String {
        match &self.to_export()[..] {
            [one] => one.name.clone(),
            all => t!("designs-count-screens", count = all.len()),
        }
    }

    /// The export's rows: what they say, their key and what they do; a group after the other.
    pub(super) fn export_rows(&self) -> Vec<Vec<(String, &'static str, Act)>> {
        let of = self.to_export();
        let n = of.len();
        let row = |words: String, as_| (words, "", Act::ExportAs(as_));
        let mut rows = vec![vec![
            row(t!("designs-export-web", count = n), As::Web),
            row(t!("designs-export-picture", count = n), As::Picture),
            row(t!("designs-export-pdf", count = n), As::Pdf),
        ]];
        if let [one] = &of[..] {
            // keys: localized where used
            let mut copies = vec![(t!("designs-copy-picture"), "⌘C", Act::Copy(Copied::Picture))];
            if one.page {
                copies.push((t!("designs-copy-html"), "⇧⌘C", Act::Copy(Copied::Html)));
            }
            // keys: end
            rows.push(copies);
        }
        let there = (self.frames().iter()).filter(|f| !super::work::is_waiting(&f.id));
        if !self.export_all && self.choosing.is_none() && there.count() > n {
            rows.push(vec![(t!("designs-export-whole"), "", Act::ExportAll)]);
        }
        rows
    }

    /// Ask where, then make the files and write them there.
    pub(super) fn export_as(&mut self, as_: As, cx: &mut Context<Self>) {
        let frames = self.to_export();
        let Some(kept) = self.kept.clone().filter(|_| !frames.is_empty()) else {
            return;
        };
        let all = kept.board.name.clone();
        // What it comes to says whether it's one file or a folder of them, so it's made first.
        let made = cx.background_spawn({
            let all = all.clone();
            async move { make(&kept, &frames, as_, &all) }
        });
        cx.spawn(async move |this, cx| {
            let made = match made.await {
                Ok(made) => made,
                Err(why) => {
                    let _ = this.update(cx, |this, cx| {
                        this.tell(t!("designs-export-failed", why = said_by(&why).shown()), cx)
                    });
                    return;
                }
            };
            let asked = this.update(cx, |_, cx| match &made {
                Made::One((name, _)) => {
                    Asks::File(cx.prompt_for_new_path(&downloads(), Some(name)))
                }
                Made::Folder(_) => Asks::Folder(cx.prompt_for_paths(PathPromptOptions {
                    files: false,
                    directories: true,
                    multiple: false,
                    prompt: Some(t!("designs-export-here").into()),
                })),
            });
            let to = match asked {
                Ok(Asks::File(rx)) => rx.await.ok().and_then(Result::ok).flatten(),
                Ok(Asks::Folder(rx)) => (rx.await.ok().and_then(Result::ok).flatten())
                    .and_then(|paths| paths.into_iter().next()),
                Err(_) => return,
            };
            // Changed their mind.
            let Some(to) = to else { return };
            let _ = this.update(cx, |this, cx| this.export_to(made, to, all, cx));
        })
        .detach();
    }

    /// Write what was made at `to`, or in a folder called `all` there.
    fn export_to(&mut self, made: Made, to: PathBuf, all: String, cx: &mut Context<Self>) {
        let written = cx.background_spawn(async move {
            match made {
                Made::One((_, bytes)) => std::fs::write(&to, bytes).map(|()| to),
                Made::Folder(files) => export::write_in(&to, &all, &files),
            }
        });
        cx.spawn(async move |this, cx| {
            let written = written.await;
            let _ = this.update(cx, |this, cx| {
                let words = match written {
                    Ok(path) => t!("designs-export-saved", file = file_name(&path)),
                    Err(why) => t!("designs-export-failed", why = why.to_string()),
                };
                this.tell(words, cx);
            });
        })
        .detach();
    }

    /// Make `as_` of what's picked, or of the `whole` board, in the folder `to`, with no question
    /// asked: the capture build's `designs export`.
    #[cfg(feature = "shots")]
    pub fn export_there(
        &mut self,
        as_: As,
        whole: bool,
        to: PathBuf,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<()> {
        self.export_all = whole;
        let kept = self
            .kept
            .clone()
            .ok_or_else(|| anyhow::anyhow!("no board"))?;
        let all = kept.board.name.clone();
        let made = make(&kept, &self.to_export(), as_, &all)?;
        let to = match &made {
            Made::One((name, _)) => to.join(name),
            Made::Folder(_) => to,
        };
        self.export_to(made, to, all, cx);
        Ok(())
    }

    /// ⌘C, ⇧⌘C: the picked screen on the clipboard.
    pub(super) fn copy(&mut self, what: Copied, cx: &mut Context<Self>) {
        let one = (self.one().map(|f| f.id.clone())).filter(|id| !super::work::is_waiting(id));
        let Some((kept, id)) = self.kept.clone().zip(one) else {
            return self.tell(t!("designs-copy-one"), cx);
        };
        let Some(f) = kept.board.shown(&id) else {
            return;
        };
        if what == Copied::Html && !f.page {
            return self.tell(t!("designs-copy-no-html", name = f.name), cx);
        }
        let name = f.name.clone();
        let read = cx.background_spawn(async move {
            anyhow::Ok(match what {
                Copied::Picture => {
                    let png = std::fs::read(designs::base(&kept.dir, &f.id))?;
                    let picture = Image::from_bytes(ImageFormat::Png, png);
                    (ClipboardItem::new_image(&picture), false)
                }
                Copied::Html => {
                    let (html, bare) = export::text(&kept, &f, PASTED)?;
                    (ClipboardItem::new_string(html), bare)
                }
            })
        });
        cx.spawn(async move |this, cx| {
            let read = read.await;
            let _ = this.update(cx, |this, cx| {
                let words = match read {
                    Ok((item, bare)) => {
                        cx.write_to_clipboard(item);
                        match what {
                            Copied::Picture => t!("designs-copied-picture", name = name),
                            Copied::Html if bare => t!("designs-copied-html-bare", name = name),
                            Copied::Html => t!("designs-copied-html", name = name),
                        }
                    }
                    Err(why) => t!("designs-copy-failed", why = said_by(&why).shown()),
                };
                this.tell(words, cx);
            });
        })
        .detach();
    }
}

/// What the system asks the person, and their answer.
enum Asks {
    File(futures::channel::oneshot::Receiver<Result<Option<PathBuf>>>),
    Folder(futures::channel::oneshot::Receiver<Result<Option<Vec<PathBuf>>>>),
}

fn file_name(path: &Path) -> String {
    (path.file_name()).map_or(String::new(), |n| n.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    // Named, not `super::*`: that would bring GPUI's `test` attribute over the standard one.
    use super::{As, Made, make, sheet};
    use trek_core::designs::{self, Frame, Kind};

    /// One screen is one file, several a folder of them; a PDF is one file either way.
    #[test]
    fn one_screen_is_a_file_and_several_a_folder() {
        let id = uuid::Uuid::now_v7().simple().to_string();
        let tmp = std::env::temp_dir().join(format!("trek-export-{id}"));
        let kept = designs::create_in(&tmp, "My board").unwrap();
        let mut png = vec![];
        let picture = image::RgbaImage::from_pixel(4, 2, image::Rgba([0, 0, 0, 0]));
        let mut out = std::io::Cursor::new(&mut png);
        picture.write_to(&mut out, image::ImageFormat::Png).unwrap();
        let frames: Vec<Frame> = ["Home", "Prices"]
            .iter()
            .map(|name| {
                let id = name.to_lowercase();
                designs::keep_pictures(&kept.dir, &id, &png, &png).unwrap();
                Frame::new(id, name, Kind::Picture, (4., 2.))
            })
            .collect();
        let called = |frames: &[Frame], as_| match make(&kept, frames, as_, "My board").unwrap() {
            Made::One((name, _)) => vec![name],
            Made::Folder(files) => files.into_iter().map(|(name, _)| name).collect(),
        };
        assert_eq!(called(&frames[..1], As::Web), ["Home.html"]);
        assert_eq!(called(&frames, As::Web), ["Home.html", "Prices.html"]);
        assert_eq!(called(&frames, As::Picture), ["Home.png", "Prices.png"]);
        assert_eq!(called(&frames[1..], As::Pdf), ["Prices.pdf"]);
        assert_eq!(called(&frames, As::Pdf), ["My board.pdf"]);
        // What's see-through is white.
        assert_eq!(sheet(&kept, &frames[0]).unwrap().rgb, [255; 24]);
        std::fs::remove_dir_all(tmp).unwrap();
    }
}
