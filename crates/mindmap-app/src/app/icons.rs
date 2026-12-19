//! Vector icons for toolbar buttons (painted directly, no font dependency).

use super::*;
use eframe::egui::{Atom, Color32, Painter, Pos2, Rect, Shape, Stroke, StrokeKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ToolbarIcon {
    AddChild,
    AddSibling,
    EditNode,
    DeleteNode,
}

/// Returns a painted 16x16 icon atom using the button's current text color.
pub(super) fn toolbar_icon(icon: ToolbarIcon) -> Atom<'static> {
    egui::Atom::paint(egui::vec2(16.0, 16.0), move |ui, args| {
        paint_icon(ui.painter(), args.rect, icon, args.fallback_text_color);
    })
}

fn paint_icon(painter: &Painter, rect: Rect, icon: ToolbarIcon, color: Color32) {
    let scale = rect.width() / 16.0;
    let point =
        |x: f32, y: f32| -> Pos2 { Pos2::new(rect.left() + x * scale, rect.top() + y * scale) };
    let stroke = Stroke::new((1.6 * scale).max(1.0), color);
    match icon {
        ToolbarIcon::AddChild => {
            // A parent node on the left connected to a plus (new child) on the right.
            let parent = Rect::from_min_max(point(1.5, 5.5), point(6.5, 10.5));
            painter.rect_stroke(parent, 2.0, stroke, StrokeKind::Inside);
            painter.line_segment([point(6.5, 8.0), point(8.5, 8.0)], stroke);
            painter.line_segment([point(8.5, 8.0), point(14.5, 8.0)], stroke);
            painter.line_segment([point(11.5, 5.0), point(11.5, 11.0)], stroke);
        }
        ToolbarIcon::AddSibling => {
            // An existing node with a plus stacked below it (new sibling).
            let node = Rect::from_min_max(point(1.5, 1.5), point(8.5, 5.5));
            painter.rect_stroke(node, 2.0, stroke, StrokeKind::Inside);
            painter.line_segment([point(5.0, 5.5), point(5.0, 8.5)], stroke);
            painter.line_segment([point(2.0, 11.5), point(8.0, 11.5)], stroke);
            painter.line_segment([point(5.0, 8.5), point(5.0, 14.5)], stroke);
        }
        ToolbarIcon::EditNode => {
            // Pencil: filled body plus tip.
            let body = vec![
                point(4.0, 10.0),
                point(11.2, 3.0),
                point(13.0, 4.8),
                point(5.8, 11.8),
            ];
            painter.add(Shape::convex_polygon(body, color, Stroke::NONE));
            let tip = vec![point(1.5, 14.5), point(3.4, 9.8), point(6.2, 12.6)];
            painter.add(Shape::convex_polygon(tip, color, Stroke::NONE));
        }
        ToolbarIcon::DeleteNode => {
            // Trash can: lid, handle, tapered body, slats.
            painter.line_segment([point(2.8, 4.2), point(13.2, 4.2)], stroke);
            painter.line_segment([point(6.0, 2.4), point(10.0, 2.4)], stroke);
            painter.line_segment([point(6.0, 2.4), point(6.0, 4.2)], stroke);
            painter.line_segment([point(10.0, 2.4), point(10.0, 4.2)], stroke);
            painter.line_segment([point(4.6, 4.2), point(5.6, 14.0)], stroke);
            painter.line_segment([point(5.6, 14.0), point(10.4, 14.0)], stroke);
            painter.line_segment([point(10.4, 14.0), point(11.4, 4.2)], stroke);
            painter.line_segment([point(6.8, 6.5), point(7.2, 11.8)], stroke);
            painter.line_segment([point(9.2, 6.5), point(8.8, 11.8)], stroke);
        }
    }
}
