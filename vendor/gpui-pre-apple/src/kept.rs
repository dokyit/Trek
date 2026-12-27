//! Trek: a window's picture without what moves by itself in it, kept so that a frame which only
//! moves a spinner draws the few pixels around it and copies the rest (`MetalRenderer::draw_patched`).
//! A picture of our own, as Metal doesn't say what a layer's drawable holds when it comes round
//! again. Kept out of metal_renderer.rs, whose items cbindgen reads into the shaders' header.

use gpui::{DevicePixels, Size, size};
use metal::{MTLPixelFormat, MTLStorageMode, MTLTextureUsage};

/// How long a window's picture is kept with no frame drawn from it.
pub(crate) const UNUSED: std::time::Duration = std::time::Duration::from_secs(1);

/// How long the pieces' texture may be much larger than they are before a smaller one is made.
const OVERSIZED: std::time::Duration = std::time::Duration::from_secs(5);

/// The sides of the pieces' texture are a multiple of this, so a piece that grows by a pixel
/// doesn't take a new one.
const STEP: i32 = 64;

/// What frames that only move something are drawn from.
pub(crate) struct Kept {
    /// The window's picture, and which one it is (`PlatformWindow::draw_patched`'s `id`).
    pub(crate) picture: metal::Texture,
    pub(crate) id: Option<u64>,
    /// It was drawn for an opaque window.
    pub(crate) opaque: bool,
    /// What moved is drawn here, then copied over the picture's copy.
    pub(crate) pieces: Option<Pieces>,
    /// When a frame was last drawn from it.
    pub(crate) used: std::time::Instant,
}

/// The texture the pieces are drawn in, with what paths among them are drawn through.
pub(crate) struct Pieces {
    pub(crate) texture: metal::Texture,
    pub(crate) paths: Option<metal::Texture>,
    pub(crate) paths_msaa: Option<metal::Texture>,
    /// When it was last not much too large (`suits`).
    pub(crate) filled: std::time::Instant,
}

pub(crate) fn texture_size(texture: &metal::TextureRef) -> Size<DevicePixels> {
    size(
        DevicePixels(texture.width() as i32),
        DevicePixels(texture.height() as i32),
    )
}

/// A texture to draw in and copy from.
pub(crate) fn new_target(device: &metal::DeviceRef, size: Size<DevicePixels>) -> metal::Texture {
    let descriptor = metal::TextureDescriptor::new();
    descriptor.set_width(size.width.0 as u64);
    descriptor.set_height(size.height.0 as u64);
    descriptor.set_pixel_format(MTLPixelFormat::BGRA8Unorm);
    descriptor.set_storage_mode(MTLStorageMode::Private);
    descriptor.set_usage(MTLTextureUsage::RenderTarget | MTLTextureUsage::ShaderRead);
    device.new_texture(&descriptor)
}

impl Pieces {
    /// Whether pieces of `size` fit, without most of it having gone to waste for a while: a
    /// shimmer's band is narrow at either end of its way and wide between.
    pub(crate) fn suits(&mut self, size: Size<DevicePixels>) -> bool {
        let has = texture_size(&self.texture);
        let area = |size: Size<DevicePixels>| size.width.0 as i64 * size.height.0 as i64;
        if area(has) <= area(room_for(size)) * 4 {
            self.filled = std::time::Instant::now();
        }
        has.width >= size.width && has.height >= size.height && !self.oversized()
    }

    fn oversized(&self) -> bool {
        self.filled.elapsed() > OVERSIZED
    }
}

/// The size of a texture for pieces of `size`, to take the place of `last`: no smaller either way,
/// or pieces now wide and now tall would have one made each time.
pub(crate) fn room_after(last: Option<&Pieces>, size: Size<DevicePixels>) -> Size<DevicePixels> {
    let room = room_for(size);
    match last {
        Some(last) if !last.oversized() => room.max(&texture_size(&last.texture)),
        _ => room,
    }
}

fn room_for(size: Size<DevicePixels>) -> Size<DevicePixels> {
    size.map(|side| DevicePixels((side.0.max(1) + STEP - 1) / STEP * STEP))
}
