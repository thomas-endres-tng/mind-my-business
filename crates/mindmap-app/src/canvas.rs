//! Canvas rendering and egui-backed text measurement.

use eframe::egui::{
    self, Color32, FontId, Painter, Pos2, Rect, Stroke, StrokeKind, Vec2 as EguiVec2,
    epaint::CubicBezierShape, epaint::PathStroke,
};
use mindmap_editor::Viewport;
use mindmap_layout::{
    FOLD_INDICATOR_RADIUS, FONT_SIZE, LayoutResult, MAX_TEXT_WIDTH, NODE_H_PADDING, NODE_RADIUS,
    NODE_V_PADDING, Rect as WorldRect, Vec2 as WorldVec2,
};
use mindmap_model::{Color, Document, NodeId, Side};

pub const CANVAS_BG: Color32 = Color32::from_rgb(0xFA, 0xFA, 0xF8);
pub const DEFAULT_NODE_FILL: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);
pub const DEFAULT_NODE_BORDER: Color32 = Color32::from_rgb(0xCF, 0xD4, 0xDC);
pub const DEFAULT_TEXT_COLOR: Color32 = Color32::from_rgb(0x1F, 0x23, 0x28);
pub const DEFAULT_EDGE_COLOR: Color32 = Color32::from_rgb(0x80, 0x80, 0x80);
pub const SELECTION_BLUE: Color32 = Color32::from_rgb(0x25, 0x63, 0xEB);
pub const FOLD_HOVER_FILL: Color32 = Color32::from_rgb(0xE8, 0xF0, 0xFE);

pub fn to_color32(color: Color) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r, color.g, color.b, color.a)
}

/// Measures text using egui's font/glyph layout so layout and painting agree.
pub struct EguiMeasurer<'a> {
    pub ctx: &'a egui::Context,
}

impl mindmap_layout::TextMeasurer for EguiMeasurer<'_> {
    fn measure(&mut self, text: &str, font_size: f32, max_width: f32) -> WorldVec2 {
        if text.is_empty() {
            return WorldVec2::new(0.0, 0.0);
        }
        let galley = self.ctx.fonts_mut(|fonts| {
            fonts.layout(
                text.to_string(),
                FontId::proportional(font_size),
                Color32::WHITE,
                max_width,
            )
        });
        let size = galley.size();
        WorldVec2::new(size.x, size.y)
    }
}

pub struct PaintParams<'a> {
    pub doc: &'a Document,
    pub layout: &'a LayoutResult,
    pub viewport: &'a Viewport,
    pub selected: NodeId,
    pub editing: Option<NodeId>,
    pub hover_indicator: Option<NodeId>,
}

/// Paints the entire map onto `painter` (already clipped to the canvas rect).
pub fn paint_map(painter: &Painter, canvas_rect: Rect, origin: Pos2, params: &PaintParams<'_>) {
    painter.rect_filled(canvas_rect, 0.0, CANVAS_BG);
    let world_view = params.viewport.visible_world_rect().expand(120.0);
    let zoom = params.viewport.zoom;

    // Edges.
    for &id in &params.layout.visible {
        if id == params.doc.root_id() {
            continue;
        }
        let Some(rect) = params.layout.rect(id) else {
            continue;
        };
        if !rect.intersects(&world_view) {
            continue;
        }
        let Some(parent) = params.doc.parent(id) else {
            continue;
        };
        let Some(parent_rect) = params.layout.rect(parent) else {
            continue;
        };
        let side = params.layout.resolved_side(id).unwrap_or(Side::Right);
        let (p0, p1) = match side {
            Side::Left => (
                params
                    .viewport
                    .world_to_screen(parent_rect.left() as f64, parent_rect.center_y() as f64),
                params
                    .viewport
                    .world_to_screen(rect.right() as f64, rect.center_y() as f64),
            ),
            Side::Right | Side::Inherit => (
                params
                    .viewport
                    .world_to_screen(parent_rect.right() as f64, parent_rect.center_y() as f64),
                params
                    .viewport
                    .world_to_screen(rect.left() as f64, rect.center_y() as f64),
            ),
        };
        let start = Pos2::new(p0.0 as f32, p0.1 as f32) + origin.to_vec2();
        let end = Pos2::new(p1.0 as f32, p1.1 as f32) + origin.to_vec2();
        let mid_x = (start.x + end.x) / 2.0;
        let points = [
            start,
            Pos2::new(mid_x, start.y),
            Pos2::new(mid_x, end.y),
            end,
        ];
        let color = params
            .doc
            .expect_node(id)
            .edge_color
            .map(to_color32)
            .unwrap_or(DEFAULT_EDGE_COLOR);
        let width = (1.5 * zoom).max(0.5);
        painter.add(CubicBezierShape::from_points_stroke(
            points,
            false,
            Color32::TRANSPARENT,
            PathStroke::new(width, color),
        ));
    }

    // Nodes: non-selected first, selected last.
    let mut order: Vec<NodeId> = params
        .layout
        .visible
        .iter()
        .copied()
        .filter(|id| *id != params.selected)
        .collect();
    order.push(params.selected);
    for id in order {
        let Some(rect) = params.layout.rect(id) else {
            continue;
        };
        if !rect.intersects(&world_view) {
            continue;
        }
        paint_node(painter, params, id, rect, origin);
    }

    // Fold indicators.
    for &id in &params.layout.visible {
        let node = params.doc.expect_node(id);
        if node.children().is_empty() {
            continue;
        }
        let Some(rect) = params.layout.rect(id) else {
            continue;
        };
        if !rect.intersects(&world_view) {
            continue;
        }
        let Some((cx, cy)) = fold_indicator_world_center(params, id, rect) else {
            continue;
        };
        let (sx, sy) = params.viewport.world_to_screen(cx as f64, cy as f64);
        let center = Pos2::new(sx as f32, sy as f32) + origin.to_vec2();
        let radius = (FOLD_INDICATOR_RADIUS * zoom).max(1.0);
        let fill = if params.hover_indicator == Some(id) {
            FOLD_HOVER_FILL
        } else {
            Color32::WHITE
        };
        painter.circle_filled(center, radius, fill);
        painter.circle_stroke(
            center,
            radius,
            Stroke::new((1.2 * zoom).max(0.6), DEFAULT_EDGE_COLOR),
        );
        let glyph = if node.folded { "+" } else { "\u{2212}" };
        let font_size = (10.0 * zoom).max(6.0);
        painter.text(
            center,
            egui::Align2::CENTER_CENTER,
            glyph,
            FontId::proportional(font_size),
            DEFAULT_TEXT_COLOR,
        );
    }

    // Selection highlight.
    if let Some(rect) = params.layout.rect(params.selected) {
        let screen = to_screen_rect(params.viewport, rect).translate(origin.to_vec2());
        if screen.intersects(canvas_rect.expand(20.0)) {
            let radius = ((NODE_RADIUS * zoom).round() as u8).max(1);
            let halo_w = (3.0 * zoom).max(1.5);
            let blue_w = (2.0 * zoom).max(1.0);
            let expanded = screen.expand(halo_w / 2.0);
            painter.rect_stroke(
                expanded,
                radius.saturating_add(1),
                Stroke::new(halo_w, Color32::WHITE),
                StrokeKind::Outside,
            );
            painter.rect_stroke(
                screen.expand(blue_w / 2.0),
                radius,
                Stroke::new(blue_w, SELECTION_BLUE),
                StrokeKind::Outside,
            );
        }
    }
}

fn fold_indicator_world_center(
    params: &PaintParams<'_>,
    id: NodeId,
    rect: WorldRect,
) -> Option<(f32, f32)> {
    let side = match id == params.doc.root_id() {
        true => Side::Right,
        false => params.layout.resolved_side(id).unwrap_or(Side::Right),
    };
    let offset = FOLD_INDICATOR_RADIUS + mindmap_layout::FOLD_INDICATOR_OFFSET;
    match side {
        Side::Left => Some((rect.left() - offset, rect.center_y())),
        Side::Right | Side::Inherit => Some((rect.right() + offset, rect.center_y())),
    }
}

fn paint_node(
    painter: &Painter,
    params: &PaintParams<'_>,
    id: NodeId,
    world: WorldRect,
    origin: Pos2,
) {
    let node = params.doc.expect_node(id);
    let screen = to_screen_rect(params.viewport, world).translate(origin.to_vec2());
    let zoom = params.viewport.zoom;
    let radius = ((NODE_RADIUS * zoom).round() as u8).max(1);
    let fill = node
        .background_color
        .map(to_color32)
        .unwrap_or(DEFAULT_NODE_FILL);
    let (border_color, border_width) = match node.background_color {
        Some(bg) => (darken(bg, 0.72), (1.5 * zoom).max(0.5)),
        None => (DEFAULT_NODE_BORDER, (1.5 * zoom).max(0.5)),
    };
    painter.rect_filled(screen, radius, fill);
    painter.rect_stroke(
        screen,
        radius,
        Stroke::new(border_width, border_color),
        StrokeKind::Inside,
    );
    if params.editing == Some(id) || node.text.is_empty() {
        return;
    }
    let text_color = node
        .text_color
        .map(to_color32)
        .unwrap_or(DEFAULT_TEXT_COLOR);
    let wrap_width = MAX_TEXT_WIDTH * zoom;
    let galley = painter.layout(
        node.text.clone(),
        FontId::proportional(FONT_SIZE * zoom),
        text_color,
        wrap_width,
    );
    let pos = screen.min + EguiVec2::new(NODE_H_PADDING * zoom, NODE_V_PADDING * zoom);
    painter
        .with_clip_rect(screen.expand(1.0))
        .galley(pos, galley, text_color);
}

fn darken(color: Color, factor: f32) -> Color32 {
    let r = (color.r as f32 * factor).clamp(0.0, 255.0) as u8;
    let g = (color.g as f32 * factor).clamp(0.0, 255.0) as u8;
    let b = (color.b as f32 * factor).clamp(0.0, 255.0) as u8;
    Color32::from_rgba_unmultiplied(r, g, b, color.a)
}

pub fn to_screen_rect(viewport: &Viewport, world: WorldRect) -> Rect {
    let s = viewport.world_rect_to_screen(world);
    Rect::from_min_size(Pos2::new(s.x, s.y), EguiVec2::new(s.width, s.height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_conversion_preserves_rgba() {
        let c = to_color32(Color::rgba(10, 20, 30, 40));
        let rgba = c.to_srgba_unmultiplied();
        assert_eq!(rgba[3], 40);
        assert!(rgba[0] > 0 && rgba[1] > 0 && rgba[2] > 0);
        let o = to_color32(Color::rgb(255, 0, 128));
        assert_eq!(o.to_srgba_unmultiplied(), [255, 0, 128, 255]);
    }
}
