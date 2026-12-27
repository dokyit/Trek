//! Trek: the parts of a window's picture that moved, cut out of its scene to be drawn by themselves
//! (`Window::draw_live`). A renderer that keeps the picture of what stands still draws these small
//! pieces over it, instead of the whole window again for a spinner in it.

use super::{PaintOperation, PrimitiveBatch, Scene};
use crate::{
    Bounds, ContentMask, DevicePixels, Path, Point, Primitive, Quad, ScaledPixels, Shadow, Size,
    TransformationMatrix, color::BackgroundTag, point, size,
};
use std::ops::Range;

/// Pieces of a window's picture, each whole: all that shows there, not only what moved.
#[derive(Default)]
pub struct ScenePatches {
    /// What the pieces show, laid out beside one another in a picture of `size`.
    pub scene: Scene,
    /// The size of that picture.
    pub size: Size<DevicePixels>,
    /// Where each piece is.
    pub places: Vec<ScenePatch>,
}

/// One of `ScenePatches`' pieces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScenePatch {
    /// Where its top left corner is in the pieces' picture.
    pub from: Point<DevicePixels>,
    /// Where it goes in the window.
    pub to: Bounds<DevicePixels>,
}

/// Room between two pieces, so that neither's edges are smoothed with the other's.
const GAP: i32 = 2;

/// The longest side the pieces' picture may have: what a texture may on every Mac.
const LONGEST: i32 = 16384;

impl ScenePatches {
    /// Cut `areas` out of `drawn`, a finished scene of a window of `viewport`. False, with nothing
    /// cut, when drawing them would save little or can't be done: then draw the window.
    pub(crate) fn cut(
        &mut self,
        drawn: &Scene,
        areas: impl Iterator<Item = Bounds<ScaledPixels>>,
        viewport: Size<DevicePixels>,
    ) -> bool {
        self.scene.clear();
        self.places.clear();
        self.size = Size::default();
        // Only a renderer for screens with subpixel text has these, and none of those keeps pictures.
        if !drawn.subpixel_sprites.is_empty() {
            return false;
        }
        for area in areas {
            self.add_place(area, viewport);
        }
        self.lay_out();
        let pixels = |size: Size<DevicePixels>| size.width.0 as i64 * size.height.0 as i64;
        // Many narrow ones can make a tall picture without making a large one.
        let longest = self.size.width.max(self.size.height).0;
        if longest > LONGEST || pixels(self.size) * 2 > pixels(viewport) {
            self.places.clear();
            return false;
        }
        let parts: Vec<_> = self
            .places
            .iter()
            .map(|place| {
                let by = point(
                    ScaledPixels((place.from.x.0 - place.to.origin.x.0) as f32),
                    ScaledPixels((place.from.y.0 - place.to.origin.y.0) as f32),
                );
                (place.to.map(|p| ScaledPixels(p.0 as f32)), by)
            })
            .collect();
        if !self.scene.copy_paths(drawn, &parts) {
            self.places.clear();
            return false;
        }
        for (within, by) in parts {
            self.scene.copy_part(drawn, within, by);
        }
        // Pieces are drawn in one go: in the order of the window's, whichever piece they're in.
        self.scene.finish();
        true
    }

    /// A piece for `area`, on whole pixels, unless another has it all.
    fn add_place(&mut self, area: Bounds<ScaledPixels>, viewport: Size<DevicePixels>) {
        let left = (area.left().0.floor() as i32).clamp(0, viewport.width.0);
        let top = (area.top().0.floor() as i32).clamp(0, viewport.height.0);
        let right = (area.right().0.ceil() as i32).clamp(left, viewport.width.0);
        let bottom = (area.bottom().0.ceil() as i32).clamp(top, viewport.height.0);
        if left == right || top == bottom {
            return;
        }
        let to = Bounds::from_corners(
            point(DevicePixels(left), DevicePixels(top)),
            point(DevicePixels(right), DevicePixels(bottom)),
        );
        let holds = |a: &Bounds<DevicePixels>, b: &Bounds<DevicePixels>| {
            a.left() <= b.left()
                && a.top() <= b.top()
                && a.right() >= b.right()
                && a.bottom() >= b.bottom()
        };
        if self.places.iter().any(|place| holds(&place.to, &to)) {
            return;
        }
        self.places.retain(|place| !holds(&to, &place.to));
        self.places.push(ScenePatch {
            from: Point::default(),
            to,
        });
    }

    /// In rows as wide as the widest piece, the tallest first.
    fn lay_out(&mut self) {
        self.places
            .sort_by_key(|place| std::cmp::Reverse(place.to.size.height.0));
        let width = self.places.iter().map(|p| p.to.size.width.0).max();
        let width = width.unwrap_or(0);
        let (mut x, mut y, mut row) = (0, 0, 0);
        for place in &mut self.places {
            let (w, h) = (place.to.size.width.0, place.to.size.height.0);
            if x > 0 && x + w > width {
                (x, y, row) = (0, y + row + GAP, 0);
            }
            place.from = point(DevicePixels(x), DevicePixels(y));
            row = row.max(h);
            x += w + GAP;
        }
        self.size = size(DevicePixels(width), DevicePixels(y + row));
    }
}

impl Scene {
    /// Where what the operations in `range` painted shows.
    pub(crate) fn painted_bounds(&self, range: Range<usize>) -> Bounds<ScaledPixels> {
        self.paint_operations[range]
            .iter()
            .filter_map(|operation| match operation {
                PaintOperation::Primitive(primitive) => Some(shown(primitive)),
                _ => None,
            })
            .filter(|bounds| !bounds.is_empty())
            .reduce(|a, b| a.union(&b))
            .unwrap_or_default()
    }

    /// Add the paths of `drawn` that show in `parts`, each clipped to its part and moved by what's
    /// with it. False when they can't look the same there: the shaders fit a path's gradient or
    /// pattern to what shows of it, so one that goes on outside would have it squeezed into the piece.
    ///
    /// Paths are drawn in the runs nothing else comes between, and where two overlap, a run of one
    /// order looks other than a run of several (`draw_paths_from_intermediate`): see to it that each
    /// is in such a run here as it's in there.
    fn copy_paths(
        &mut self,
        drawn: &Scene,
        parts: &[(Bounds<ScaledPixels>, Point<ScaledPixels>)],
    ) -> bool {
        let shows = |path: &Path<ScaledPixels>, within: &Bounds<ScaledPixels>| {
            !path.clipped_bounds().intersect(within).is_empty()
        };
        if !(drawn.paths.iter()).any(|path| parts.iter().any(|(within, _)| shows(path, within))) {
            return true;
        }
        for batch in drawn.batches() {
            let PrimitiveBatch::Paths(run) = batch else {
                continue;
            };
            let run = &drawn.paths[run];
            let start = self.paths.len();
            for path in run {
                for (within, by) in parts.iter().filter(|(within, _)| shows(path, within)) {
                    let all = path.clipped_bounds();
                    if path.color.tag != BackgroundTag::Solid && all.intersect(within) != all {
                        return false;
                    }
                    let clip = |mask: &ContentMask<ScaledPixels>| ContentMask {
                        bounds: mask.bounds.intersect(within) + *by,
                    };
                    let mut path = path.clone();
                    path.content_mask = clip(&path.content_mask);
                    path.bounds = path.bounds + *by;
                    for vertex in &mut path.vertices {
                        vertex.xy_position = vertex.xy_position + *by;
                        vertex.content_mask = clip(&vertex.content_mask);
                    }
                    self.paths.push(path);
                }
            }
            if self.paths.len() == start {
                continue;
            }
            self.end_run(start, run);
        }
        true
    }

    /// Have the paths left of `drawn` (`set_still`) drawn in the runs they were in there, whatever
    /// was taken out from between or beside them: `copy_paths` says why.
    pub(crate) fn keep_runs(&mut self, drawn: &Scene) {
        if self.paths.is_empty() {
            return;
        }
        let mut left = std::mem::take(&mut self.paths).into_iter().peekable();
        for batch in drawn.batches() {
            let PrimitiveBatch::Paths(run) = batch else {
                continue;
            };
            let run = &drawn.paths[run];
            let start = self.paths.len();
            let highest = run[run.len() - 1].order;
            while let Some(path) = left.next_if(|path| path.order <= highest) {
                self.paths.push(path);
            }
            if self.paths.len() > start {
                self.end_run(start, run);
            }
        }
        self.finish();
    }

    /// The paths from `start` on are what's here of `run`, a run of another scene's: see to it that
    /// they're one here, and of several orders if it is.
    fn end_run(&mut self, start: usize, run: &[Path<ScaledPixels>]) {
        let (lowest, highest) = (run[0].order, run[run.len() - 1].order);
        if start > 0 {
            // Something came between it and the last run: here, a quad with no size.
            self.quads.push(Quad {
                order: lowest,
                ..Default::default()
            });
        }
        if lowest != highest {
            // A run of several orders stays one: a path with nothing in it for those left out.
            for order in [lowest, highest] {
                if !self.paths[start..].iter().any(|path| path.order == order) {
                    let mut empty = self.paths[start].clone();
                    empty.order = order;
                    empty.vertices.clear();
                    self.paths.push(empty);
                }
            }
        }
    }

    /// Add what else of `drawn` shows `within`, clipped to it and moved `by`, each at its order.
    fn copy_part(&mut self, drawn: &Scene, within: Bounds<ScaledPixels>, by: Point<ScaledPixels>) {
        let clip = |mask: &ContentMask<ScaledPixels>| ContentMask {
            bounds: mask.bounds.intersect(&within) + by,
        };
        let seen = |bounds: Bounds<ScaledPixels>, mask: &ContentMask<ScaledPixels>| {
            !bounds.intersect(&mask.bounds).intersect(&within).is_empty()
        };
        for shadow in &drawn.shadows {
            if seen(shadow_bounds(shadow), &shadow.content_mask) {
                let mut shadow = *shadow;
                shadow.content_mask = clip(&shadow.content_mask);
                shadow.bounds = shadow.bounds + by;
                shadow.element_bounds = shadow.element_bounds + by;
                self.shadows.push(shadow);
            }
        }
        for quad in &drawn.quads {
            if seen(quad.bounds, &quad.content_mask) {
                let mut quad = *quad;
                quad.content_mask = clip(&quad.content_mask);
                quad.bounds = quad.bounds + by;
                self.quads.push(quad);
            }
        }
        for underline in &drawn.underlines {
            if seen(underline.bounds, &underline.content_mask) {
                let mut underline = *underline;
                underline.content_mask = clip(&underline.content_mask);
                underline.bounds = underline.bounds + by;
                self.underlines.push(underline);
            }
        }
        for sprite in &drawn.monochrome_sprites {
            let bounds = turned(sprite.bounds, &sprite.transformation);
            if seen(bounds, &sprite.content_mask) {
                let mut sprite = *sprite;
                sprite.content_mask = clip(&sprite.content_mask);
                sprite.bounds = sprite.bounds + by;
                sprite.transformation = moved(sprite.transformation, by);
                self.monochrome_sprites.push(sprite);
            }
        }
        for sprite in &drawn.polychrome_sprites {
            if seen(sprite.bounds, &sprite.content_mask) {
                let mut sprite = *sprite;
                sprite.content_mask = clip(&sprite.content_mask);
                sprite.bounds = sprite.bounds + by;
                self.polychrome_sprites.push(sprite);
            }
        }
        for surface in &drawn.surfaces {
            if seen(surface.bounds, &surface.content_mask) {
                let mut surface = surface.clone();
                surface.content_mask = clip(&surface.content_mask);
                surface.bounds = surface.bounds + by;
                self.surfaces.push(surface);
            }
        }
    }
}

/// Where `primitive` shows: its bounds don't say for a shadow (its blur is around them) or a
/// turned icon.
fn shown(primitive: &Primitive) -> Bounds<ScaledPixels> {
    let bounds = match primitive {
        Primitive::Shadow(shadow) => shadow_bounds(shadow),
        Primitive::MonochromeSprite(sprite) => turned(sprite.bounds, &sprite.transformation),
        Primitive::SubpixelSprite(sprite) => turned(sprite.bounds, &sprite.transformation),
        _ => *primitive.bounds(),
    };
    bounds.intersect(&primitive.content_mask().bounds)
}

/// As the shaders draw it.
fn shadow_bounds(shadow: &Shadow) -> Bounds<ScaledPixels> {
    if shadow.inset != 0 {
        shadow.element_bounds
    } else {
        shadow
            .bounds
            .dilate(ScaledPixels(3. * shadow.blur_radius.0))
    }
}

/// The upright rectangle around `bounds` as `matrix` turns, scales and moves them.
fn turned(bounds: Bounds<ScaledPixels>, matrix: &TransformationMatrix) -> Bounds<ScaledPixels> {
    if *matrix == TransformationMatrix::unit() {
        return bounds;
    }
    let [[a, b], [c, d]] = matrix.rotation_scale;
    let [tx, ty] = matrix.translation;
    let corners = [
        bounds.origin,
        bounds.top_right(),
        bounds.bottom_left(),
        bounds.bottom_right(),
    ]
    .map(|p| (a * p.x.0 + b * p.y.0 + tx, c * p.x.0 + d * p.y.0 + ty));
    let min = |of: fn(&(f32, f32)) -> f32| corners.iter().map(of).fold(f32::INFINITY, f32::min);
    let max = |of: fn(&(f32, f32)) -> f32| corners.iter().map(of).fold(f32::NEG_INFINITY, f32::max);
    Bounds::from_corners(
        point(ScaledPixels(min(|p| p.0)), ScaledPixels(min(|p| p.1))),
        point(ScaledPixels(max(|p| p.0)), ScaledPixels(max(|p| p.1))),
    )
}

/// `matrix` for something that has itself moved `by`: it ends up moved by the same.
fn moved(matrix: TransformationMatrix, by: Point<ScaledPixels>) -> TransformationMatrix {
    if matrix == TransformationMatrix::unit() {
        return matrix;
    }
    let [[a, b], [c, d]] = matrix.rotation_scale;
    let [tx, ty] = matrix.translation;
    TransformationMatrix {
        rotation_scale: matrix.rotation_scale,
        translation: [
            tx + by.x.0 - (a * by.x.0 + b * by.y.0),
            ty + by.y.0 - (c * by.x.0 + d * by.y.0),
        ],
    }
}
