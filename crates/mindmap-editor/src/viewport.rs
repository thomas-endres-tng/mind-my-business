//! Viewport transform between world (layout) and logical screen coordinates.

use mindmap_layout::{FIT_PADDING, Rect};

use crate::{MAX_ZOOM, MIN_ZOOM, REVEAL_MARGIN};

/// Viewport transform: `screen = (world - camera) * zoom + size / 2`.
#[derive(Debug, Clone, PartialEq)]
pub struct Viewport {
    pub camera_x: f64,
    pub camera_y: f64,
    pub zoom: f32,
    pub width: f32,
    pub height: f32,
}

impl Default for Viewport {
    fn default() -> Self {
        Self {
            camera_x: 0.0,
            camera_y: 0.0,
            zoom: 1.0,
            width: 800.0,
            height: 600.0,
        }
    }
}

impl Viewport {
    pub fn new(width: f32, height: f32) -> Self {
        Self {
            width: width.max(1.0),
            height: height.max(1.0),
            ..Self::default()
        }
    }

    pub fn set_size(&mut self, width: f32, height: f32) {
        self.width = width.max(1.0);
        self.height = height.max(1.0);
    }

    pub fn zoom_percent(&self) -> i32 {
        (self.zoom * 100.0).round() as i32
    }

    pub fn world_to_screen(&self, wx: f64, wy: f64) -> (f64, f64) {
        let z = self.zoom as f64;
        (
            (wx - self.camera_x) * z + self.width as f64 / 2.0,
            (wy - self.camera_y) * z + self.height as f64 / 2.0,
        )
    }

    pub fn screen_to_world(&self, sx: f64, sy: f64) -> (f64, f64) {
        let z = self.zoom as f64;
        (
            (sx - self.width as f64 / 2.0) / z + self.camera_x,
            (sy - self.height as f64 / 2.0) / z + self.camera_y,
        )
    }

    /// Converts a world rectangle to logical screen coordinates (x/y = top-left).
    pub fn world_rect_to_screen(&self, rect: Rect) -> Rect {
        let (x0, y0) = self.world_to_screen(rect.left() as f64, rect.top() as f64);
        let (x1, y1) = self.world_to_screen(rect.right() as f64, rect.bottom() as f64);
        Rect::new(x0 as f32, y0 as f32, (x1 - x0) as f32, (y1 - y0) as f32)
    }

    pub fn screen_to_world_rect(&self, rect: Rect) -> Rect {
        let (wx0, wy0) = self.screen_to_world(rect.left() as f64, rect.top() as f64);
        let (wx1, wy1) = self.screen_to_world(rect.right() as f64, rect.bottom() as f64);
        Rect::new(
            wx0 as f32,
            wy0 as f32,
            (wx1 - wx0) as f32,
            (wy1 - wy0) as f32,
        )
    }

    pub fn visible_world_rect(&self) -> Rect {
        self.screen_to_world_rect(Rect::new(0.0, 0.0, self.width, self.height))
    }

    /// Zooms by `factor` about a logical screen point, keeping the world point fixed.
    pub fn zoom_about(&mut self, factor: f32, sx: f32, sy: f32) {
        if !factor.is_finite() || factor <= 0.0 {
            return;
        }
        let new_zoom = (self.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        if (new_zoom - self.zoom).abs() < f32::EPSILON {
            return;
        }
        let (wx, wy) = self.screen_to_world(sx as f64, sy as f64);
        self.zoom = new_zoom;
        let z = self.zoom as f64;
        self.camera_x = wx - (sx as f64 - self.width as f64 / 2.0) / z;
        self.camera_y = wy - (sy as f64 - self.height as f64 / 2.0) / z;
    }

    /// Keyboard zoom: anchored at viewport center, then reveals selection if completely outside.
    pub fn zoom_keyboard(&mut self, factor: f32, selected_rect: Option<Rect>) {
        self.zoom_about(factor, self.width / 2.0, self.height / 2.0);
        if let Some(rect) = selected_rect
            && !self.rect_intersects_viewport(rect)
        {
            self.ensure_visible(rect, REVEAL_MARGIN);
        }
    }

    pub fn actual_size(&mut self, selected_rect: Option<Rect>) {
        let (wx, wy) = self.screen_to_world(self.width as f64 / 2.0, self.height as f64 / 2.0);
        self.zoom = 1.0;
        self.camera_x = wx;
        self.camera_y = wy;
        if let Some(rect) = selected_rect
            && !self.rect_intersects_viewport(rect)
        {
            self.ensure_visible(rect, REVEAL_MARGIN);
        }
    }

    fn rect_intersects_viewport(&self, world_rect: Rect) -> bool {
        let s = self.world_rect_to_screen(world_rect);
        s.intersects(&Rect::new(0.0, 0.0, self.width, self.height))
    }

    /// Fit bounds into the viewport: zoom = min(1.0, fit scale) clamped to zoom range.
    pub fn fit(&mut self, bounds: Rect) {
        let padded = bounds.expand(FIT_PADDING);
        let scale_x = if padded.width > 0.0 {
            self.width / padded.width
        } else {
            1.0
        };
        let scale_y = if padded.height > 0.0 {
            self.height / padded.height
        } else {
            1.0
        };
        let scale = scale_x.min(scale_y).min(1.0).clamp(MIN_ZOOM, MAX_ZOOM);
        self.zoom = scale;
        self.camera_x = bounds.center_x() as f64;
        self.camera_y = bounds.center_y() as f64;
    }

    /// Pans content by a screen-space delta.
    pub fn pan(&mut self, dx: f32, dy: f32) {
        let z = self.zoom as f64;
        self.camera_x -= dx as f64 / z;
        self.camera_y -= dy as f64 / z;
    }

    /// Minimally pans so `world_rect` is visible with `margin` logical px.
    pub fn ensure_visible(&mut self, world_rect: Rect, margin: f32) {
        let screen = self.world_rect_to_screen(world_rect);
        let oversized =
            screen.width > self.width - 2.0 * margin || screen.height > self.height - 2.0 * margin;
        let (mut shift_x, mut shift_y) = if oversized {
            (margin - screen.left(), margin - screen.top())
        } else {
            (0.0, 0.0)
        };
        if !oversized {
            if screen.left() < margin {
                shift_x = margin - screen.left();
            } else if screen.right() > self.width - margin {
                shift_x = (self.width - margin) - screen.right();
            }
            if screen.top() < margin {
                shift_y = margin - screen.top();
            } else if screen.bottom() > self.height - margin {
                shift_y = (self.height - margin) - screen.bottom();
            }
        }
        if shift_x != 0.0 || shift_y != 0.0 {
            self.pan(shift_x, shift_y);
        }
    }
}
