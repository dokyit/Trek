//! Trek: small things that move by themselves (a spinner, a hiker on a trail) painted again over a
//! frame that otherwise stands as it was drawn.
//!
//! GPUI moves something by notifying its view, which marks every view around it as changed, so a
//! 12 px spinner has the composer it sits in built, laid out and painted again for each of its
//! frames. What's painted with [`Window::paint_live`] is kept with the frame instead: when its time
//! comes, only it is painted again, over the rest as it was last drawn. No view renders and nothing
//! is laid out. A frame that a view did change for is drawn as ever, live paints with it.
//!
//! On a Mac the GPU draws little more: the renderer keeps the picture of what stands still, and is
//! given only the pieces of the window something moved in (`ScenePatches`). Elsewhere it draws the
//! whole scene.

use super::{Window, WindowInvalidator};
use crate::{
    App, Bounds, ContentMask, DrawOrder, DrawPhase, Pixels, Primitive, ScaledPixels, Scene,
    ScenePatches, Task,
};
use std::{cell::Cell, mem, ops::Range, rc::Rc, time::Duration};

/// Something painted with [`Window::paint_live`] in a frame, and all it takes to paint it again.
#[derive(Clone)]
pub(crate) struct LivePaint {
    /// What it painted in the frame's scene, its layer included.
    operations: Range<usize>,
    /// The order that layer was drawn at: over what's under it, under what came after.
    order: DrawOrder,
    bounds: Bounds<Pixels>,
    covers: Bounds<ScaledPixels>,
    mask: ContentMask<Pixels>,
    opacity: f32,
    every: Duration,
    paint: Rc<dyn Fn(Bounds<Pixels>, &mut Window, &mut App)>,
}

/// A window's frames that only paint its live paints again (`LivePaint`).
#[derive(Default)]
pub(crate) struct LiveFrames {
    /// Time to paint them again: set by `clock`, read by the platform's frame request.
    pub(crate) due: Rc<Cell<bool>>,
    /// Sets `due` as often as the briskest of them wants, while there are any.
    clock: Option<(Duration, Task<()>)>,
    /// The last frame drawn without its live paints, once one of these frames has needed it.
    still: Option<Scene>,
    /// Which `still` it is: a renderer that has drawn it needn't again.
    still_id: u64,
    /// That with the live paints as they are now, when `shown`.
    scene: Scene,
    shown: bool,
    /// The pieces of `scene` the live paints are in, when `patched`: over `still` they're all of it.
    patches: ScenePatches,
    patched: bool,
    /// The clock had them painted again, as pieces, since a view last changed: likely it will after
    /// the next change too.
    keeps: bool,
    /// How many have been drawn.
    drawn: u64,
}

/// What [`Window::record_paint`] painted.
pub struct PaintRecording(Vec<Primitive>);

impl Window {
    /// Paint `paint` in `bounds`, now and again every `every` by itself: between frames that a view
    /// changes for, it's called again and drawn over the rest of the window as that was, without
    /// rendering, laying out or painting anything else. For what moves steadily (a spinner, a
    /// shimmer), which takes its place in time from a clock of its own.
    ///
    /// It paints and nothing more: it can't notify, lay out elements or listen for events, and what
    /// it paints is all one layer (shadows under quads under paths under text). Out of sight
    /// (scrolled away, clipped) it isn't painted and asks for no frames. This method should only be
    /// called as part of the paint phase of element drawing.
    pub fn paint_live(
        &mut self,
        bounds: Bounds<Pixels>,
        every: Duration,
        cx: &mut App,
        paint: impl Fn(Bounds<Pixels>, &mut Window, &mut App) + 'static,
    ) {
        self.invalidator.debug_assert_paint();
        // Part of another: painted with it.
        if self.next_frame.scene.holds_layer() {
            return paint(bounds, self, cx);
        }
        let mask = self.content_mask();
        let seen = bounds.intersect(&mask.bounds);
        if seen.is_empty() {
            return;
        }
        let live = LivePaint {
            operations: 0..0,
            order: 0,
            bounds,
            covers: self.cover_bounds(seen),
            mask,
            opacity: self.element_opacity,
            every,
            paint: Rc::new(paint),
        };
        self.paint_live_in_frame(live, cx);
    }

    /// Paint `paint` somewhere out of sight and keep what it painted, for [`Self::paint_recorded`].
    /// For text a live paint shows, which can be laid out and drawn only once, with its element.
    pub fn record_paint(&mut self, paint: impl FnOnce(&mut Window)) -> PaintRecording {
        self.invalidator.debug_assert_paint();
        let scene = mem::take(&mut self.next_frame.scene);
        paint(self);
        let mut recorded = mem::replace(&mut self.next_frame.scene, scene);
        PaintRecording(recorded.take_primitives())
    }

    /// Paint what `recording` painted, where it was, within the current content mask.
    pub fn paint_recorded(&mut self, recording: &PaintRecording) {
        self.invalidator.debug_assert_paint();
        let mask = self.snapped_content_mask();
        for primitive in &recording.0 {
            let mut primitive = primitive.clone();
            primitive.clip(&mask);
            self.next_frame.scene.insert_primitive(primitive);
        }
    }

    /// How many frames only painted live paints again.
    pub fn live_frames(&self) -> u64 {
        self.live.drawn
    }

    /// How often this window paints its live paints again, while it has any.
    pub fn live_pace(&self) -> Option<Duration> {
        self.live.clock.as_ref().map(|(every, _)| *every)
    }

    /// Paint `live` into the frame being drawn, and keep it with that frame.
    fn paint_live_in_frame(&mut self, mut live: LivePaint, cx: &mut App) {
        let start = self.next_frame.scene.len();
        live.order = self.run_live_paint(&live, None, cx);
        live.operations = start..self.next_frame.scene.len();
        self.next_frame.live_paints.push(live);
    }

    fn run_live_paint(
        &mut self,
        live: &LivePaint,
        order: Option<DrawOrder>,
        cx: &mut App,
    ) -> DrawOrder {
        let order = self.next_frame.scene.hold_layer(live.covers, order);
        let opacity = mem::replace(&mut self.element_opacity, live.opacity);
        self.content_mask_stack.push(live.mask);
        // Painted the same with its frame, inside its elements, as over it later.
        let clips = mem::take(&mut self.rounded_clips);
        (live.paint)(live.bounds, self, cx);
        self.rounded_clips = clips;
        self.content_mask_stack.pop();
        self.element_opacity = opacity;
        self.next_frame.scene.release_layer();
        order
    }

    /// A cached view's part of the last frame's scene (`operations`), painted as it was but for
    /// the live paints in it (`live`, of the last frame's), which move on.
    pub(super) fn replay_with_live(
        &mut self,
        operations: Range<usize>,
        live: Range<usize>,
        cx: &mut App,
    ) {
        let mut at = operations.start;
        for ix in live {
            let live = self.rendered_frame.live_paints[ix].clone();
            self.next_frame
                .scene
                .replay(at..live.operations.start, &self.rendered_frame.scene);
            at = live.operations.end;
            self.paint_live_in_frame(live, cx);
        }
        self.next_frame
            .scene
            .replay(at..operations.end, &self.rendered_frame.scene);
    }

    /// A frame was drawn: what it painted live moves over it from now on.
    pub(super) fn live_frame_drawn(&mut self, cx: &mut App) {
        self.live.due.set(false);
        self.live.still = None;
        self.live.shown = false;
        if self.rendered_frame.live_paints.is_empty() {
            // Nothing moves any more: let the copy go.
            self.live.scene = Scene::default();
            self.live.patches = ScenePatches::default();
            self.live.keeps = false;
        }
        self.pace_live_frames(cx);
    }

    /// Set the clock for the last frame's live paints: none while nobody sees the window (it's
    /// minimized, or wholly behind others).
    pub(super) fn pace_live_frames(&mut self, cx: &mut App) {
        let every = self
            .rendered_frame
            .live_paints
            .iter()
            .map(|live| live.every)
            .min()
            .filter(|_| self.is_visible());
        if self.live_pace() == every {
            return;
        }
        self.live.clock = every.map(|every| {
            (
                every,
                clock(every, self.live.due.clone(), self.invalidator.clone(), cx),
            )
        });
    }

    /// A frame a view changed for was drawn, between frames that only move live paints: show it as
    /// one of those, so that the renderer draws the whole window for it once and not twice (the
    /// frame, then the picture of it to move things over). Not while view after view changes (an
    /// answer streams, the window is resized): no frame would be drawn from that picture.
    pub(super) fn keep_drawn_frame(&mut self, cx: &mut App) {
        if mem::take(&mut self.live.keeps) {
            self.paint_live_again(cx);
        }
    }

    /// The window changed size: the next frame is likely not the last to change.
    pub(super) fn keep_no_frame(&mut self) {
        self.live.keeps = false;
    }

    /// Paint the last frame's live paints again, over the rest of it as it was drawn. To show it,
    /// use `present`.
    pub(crate) fn draw_live(&mut self, cx: &mut App) {
        if self.paint_live_again(cx) {
            self.live.drawn += 1;
            self.live.keeps = self.live.patched;
        }
    }

    /// False, and nothing painted, when the last frame has no live paints.
    fn paint_live_again(&mut self, cx: &mut App) -> bool {
        self.live.due.set(false);
        let live = mem::take(&mut self.rendered_frame.live_paints);
        if live.is_empty() {
            return false;
        }
        let still = self.live.still.take().unwrap_or_else(|| {
            let mut still = Scene::default();
            still.set_still(
                &self.rendered_frame.scene,
                live.iter().map(|l| l.operations.clone()),
            );
            if self.platform_window.draws_patches() {
                still.keep_runs(&self.rendered_frame.scene);
            }
            self.live.still_id += 1;
            still
        });
        let mut scene = mem::take(&mut self.live.scene);
        scene.copy_drawn(&still);
        self.live.still = Some(still);
        // They paint into the next frame's scene, as everything does.
        let next = mem::replace(&mut self.next_frame.scene, scene);
        self.invalidator.set_phase(DrawPhase::Paint);
        let mut areas = Vec::with_capacity(live.len());
        for live in &live {
            let start = self.next_frame.scene.len();
            self.run_live_paint(live, Some(live.order), cx);
            let painted = start..self.next_frame.scene.len();
            areas.push(self.next_frame.scene.painted_bounds(painted));
        }
        self.invalidator.set_phase(DrawPhase::None);
        let mut scene = mem::replace(&mut self.next_frame.scene, next);
        scene.finish();
        self.live.patched = self.platform_window.draws_patches() && {
            let viewport = self.platform_window.content_size();
            let viewport = viewport.to_device_pixels(self.platform_scale_factor);
            self.live.patches.cut(&scene, areas.into_iter(), viewport)
        };
        self.live.scene = scene;
        self.live.shown = true;
        self.rendered_frame.live_paints = live;
        self.needs_present.set(true);
        true
    }

    /// Draw what the platform's next frame would be when only live paints are due: false, and
    /// nothing drawn, when none are or a view has changed as well.
    #[cfg(any(test, feature = "test-support"))]
    pub fn draw_live_if_due(&mut self, cx: &mut App) -> bool {
        let due = self.live.due.get() && !self.invalidator.is_dirty();
        if due {
            self.draw_live(cx);
        }
        due
    }

    /// Hand the platform the frame to show.
    pub(super) fn draw_shown(&self) {
        let live = &self.live;
        match &live.still {
            Some(still) if live.shown && live.patched => {
                self.platform_window
                    .draw_patched(still, live.still_id, &live.patches)
            }
            _ => self.platform_window.draw(self.shown_scene()),
        }
    }

    /// The window as `present` has the platform draw it, for tests: from the pieces that moved,
    /// when it's drawn so (true with it), else whole, as [`Self::render_to_image`] always is.
    #[cfg(any(test, feature = "test-support"))]
    pub fn render_presented_to_image(&self) -> anyhow::Result<(image::RgbaImage, bool)> {
        let live = &self.live;
        match &live.still {
            Some(still) if live.shown && live.patched => {
                let image = self.platform_window.render_patched_to_image(
                    still,
                    live.still_id,
                    &live.patches,
                )?;
                Ok((image, true))
            }
            _ => Ok((self.render_to_image()?, false)),
        }
    }

    /// The scene on show: the last frame drawn, or that with its live paints as they've moved on.
    pub(super) fn shown_scene(&self) -> &Scene {
        if self.live.shown {
            &self.live.scene
        } else {
            &self.rendered_frame.scene
        }
    }
}

fn clock(
    every: Duration,
    due: Rc<Cell<bool>>,
    invalidator: WindowInvalidator,
    cx: &App,
) -> Task<()> {
    let timers = cx.background_executor().clone();
    cx.foreground_executor().spawn(async move {
        loop {
            timers.timer(every).await;
            due.set(true);
            invalidator.wake_platform();
        }
    })
}
