//! A GL texture that an mpv render context draws into, shown by egui as an
//! image. The hover preview and the preview pane each own one.
//! (Trimmed from scrub's `surface.rs`: no color sampling.)

use eframe::egui::TextureId;
use eframe::glow::{self, HasContext};

use crate::mpv::RenderContext;

pub struct Surface {
    pub render: Option<RenderContext>,
    tex: Option<glow::Texture>,
    fbo: Option<glow::Framebuffer>,
    w: i32,
    h: i32,
    tex_id: Option<TextureId>,
}

impl Surface {
    pub fn new(render: Option<RenderContext>) -> Self {
        Self { render, tex: None, fbo: None, w: 0, h: 0, tex_id: None }
    }

    /// Make sure the texture is `w`x`h`, then draw mpv's newest frame into it
    /// if there is one. Returns the texture and whether a new frame was drawn.
    /// Must run on the GL thread (inside eframe's update).
    pub fn update(&mut self, gl: &glow::Context, frame: &mut eframe::Frame, w: i32, h: i32) -> (Option<TextureId>, bool) {
        if w <= 0 || h <= 0 {
            return (self.tex_id, false);
        }
        let resized = unsafe { self.ensure(gl, frame, w, h) };
        let mut drew = false;
        if let (Some(r), Some(fbo)) = (&self.render, self.fbo) {
            if r.needs_frame() || resized {
                unsafe {
                    gl.disable(glow::FRAMEBUFFER_SRGB);
                    // egui leaves its last clip rect as the scissor; it would crop mpv's frame.
                    gl.disable(glow::SCISSOR_TEST);
                    gl.disable(glow::BLEND);
                    r.render(fbo.0.get() as i32, w, h);
                    reset_gl(gl);
                }
                drew = true;
            }
        }
        (self.tex_id, drew)
    }

    unsafe fn ensure(&mut self, gl: &glow::Context, frame: &mut eframe::Frame, w: i32, h: i32) -> bool {
        if self.tex.is_none() {
            let tex = gl.create_texture().expect("create texture");
            gl.bind_texture(glow::TEXTURE_2D, Some(tex));
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
            gl.bind_texture(glow::TEXTURE_2D, None);
            self.fbo = Some(gl.create_framebuffer().expect("create framebuffer"));
            self.tex_id = Some(frame.register_native_glow_texture(tex));
            self.tex = Some(tex);
        }
        if self.w == w && self.h == h {
            return false;
        }
        let (tex, fbo) = (self.tex.unwrap(), self.fbo.unwrap());
        gl.bind_texture(glow::TEXTURE_2D, Some(tex));
        // SRGB8_ALPHA8: egui decodes sampled textures from sRGB, and mpv's
        // pixels are already sRGB (plain RGBA8 washes the picture out).
        gl.tex_image_2d(
            glow::TEXTURE_2D, 0, glow::SRGB8_ALPHA8 as i32, w, h, 0,
            glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(None),
        );
        gl.bind_texture(glow::TEXTURE_2D, None);
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
        gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(tex), 0);
        gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        self.w = w;
        self.h = h;
        true
    }
}

/// mpv leaves its own GL state behind; put back what egui's painter expects
/// (the same list scrub resets after every mpv render).
unsafe fn reset_gl(gl: &glow::Context) {
    gl.bind_framebuffer(glow::FRAMEBUFFER, None);
    for unit in 0..8 {
        gl.bind_sampler(unit, None);
    }
    gl.bind_buffer(glow::PIXEL_UNPACK_BUFFER, None);
    gl.bind_buffer(glow::PIXEL_PACK_BUFFER, None);
    gl.bind_buffer(glow::ARRAY_BUFFER, None);
    gl.bind_vertex_array(None);
    gl.use_program(None);
    gl.active_texture(glow::TEXTURE0);
    gl.pixel_store_i32(glow::UNPACK_ROW_LENGTH, 0);
    gl.pixel_store_i32(glow::UNPACK_SKIP_ROWS, 0);
    gl.pixel_store_i32(glow::UNPACK_SKIP_PIXELS, 0);
    gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 4);
    gl.pixel_store_i32(glow::PACK_ROW_LENGTH, 0);
    gl.pixel_store_i32(glow::PACK_ALIGNMENT, 4);
    gl.disable(glow::STENCIL_TEST);
    gl.disable(glow::RASTERIZER_DISCARD);
    gl.color_mask(true, true, true, true);
}
