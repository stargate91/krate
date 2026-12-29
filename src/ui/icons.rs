use eframe::egui::{self, Color32, Pos2, Rect, Stroke, Vec2, pos2, vec2};

const APP_ICON_PNG: &[u8] = include_bytes!("../../assets/krate-128.png");
const APP_LOGO_PNG: &[u8] = include_bytes!("../../assets/krate.png");

/// Decode the embedded application icon for the OS window and taskbar.
pub fn build_app_icon() -> egui::IconData {
    let img = image::load_from_memory(APP_ICON_PNG).expect("embedded krate-128.png must decode");
    let rgba = img.to_rgba8();
    let (width, height) = rgba.dimensions();
    egui::IconData {
        rgba: rgba.into_raw(),
        width,
        height,
    }
}

/// Load the high-resolution application logo texture for in-app branding.
pub fn load_app_logo_texture(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let img = match image::load_from_memory(APP_LOGO_PNG) {
        Ok(i) => i,
        Err(e) => {
            tracing::error!(error = %e, "Failed decoding embedded krate.png logo");
            return None;
        }
    };
    let rgba = img.to_rgba8();
    let (width, height) = rgba.dimensions();
    let color_image =
        egui::ColorImage::from_rgba_unmultiplied([width as usize, height as usize], rgba.as_raw());
    Some(ctx.load_texture("krate_app_logo", color_image, egui::TextureOptions::LINEAR))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconKind {
    Folder,
    FolderAdd,
    Star,
    Plus,
    Save,
    RemoveTag,
    ReadTag,
    Undo,
    Redo,
    Revert,
    Search,
    Filter,
    TagPanel,
    ExtendedTags,
    Playlist,
    Export,
    Refresh,
    Play,
    Pause,
    Stop,
    TagToFile,
    FileToTag,
    FileToFile,
    TextToTag,
    TagToTag,
    Actions,
    Globe,
    Bolt,
    Hash,
    Options,
    Explorer,
    Columns,
    ThemeDark,
    ThemeLight,
    ThemeSystem,
    ArrowUp,
    ArrowDown,
    Warning,
    DirtyDot,
    Clear,
    Edit,
    Duplicate,
}

pub fn paint_icon(painter: &egui::Painter, rect: Rect, icon: IconKind, color: Color32) {
    let s = rect.width().min(rect.height());
    let c = rect.center();
    let stroke = Stroke::new((s * 0.11).clamp(1.1, 1.8), color);

    let p = |x: f32, y: f32| -> Pos2 { pos2(c.x + (x - 0.5) * s, c.y + (y - 0.5) * s) };

    match icon {
        IconKind::Folder => {
            let pts = [
                p(0.12, 0.24),
                p(0.38, 0.24),
                p(0.46, 0.34),
                p(0.88, 0.34),
                p(0.88, 0.78),
                p(0.12, 0.78),
            ];
            painter.add(egui::Shape::closed_line(pts.to_vec(), stroke));
        }
        IconKind::FolderAdd => {
            let pts = [
                p(0.12, 0.24),
                p(0.38, 0.24),
                p(0.46, 0.34),
                p(0.86, 0.34),
                p(0.86, 0.50),
            ];
            painter.line(pts.to_vec(), stroke);
            painter.line_segment([p(0.12, 0.24), p(0.12, 0.78)], stroke);
            painter.line_segment([p(0.12, 0.78), p(0.52, 0.78)], stroke);
            painter.line_segment([p(0.72, 0.54), p(0.72, 0.86)], stroke);
            painter.line_segment([p(0.56, 0.70), p(0.88, 0.70)], stroke);
        }
        IconKind::Star => {
            let mut pts = Vec::with_capacity(10);
            for i in 0..10 {
                let angle = -std::f32::consts::FRAC_PI_2
                    + (i as f32) * std::f32::consts::PI / 5.0;
                let r = if i % 2 == 0 { 0.38 } else { 0.16 };
                pts.push(p(0.50 + r * angle.cos(), 0.52 + r * angle.sin()));
            }
            painter.add(egui::Shape::closed_line(pts, stroke));
        }
        IconKind::Plus => {
            painter.line_segment([p(0.5, 0.18), p(0.5, 0.82)], stroke);
            painter.line_segment([p(0.18, 0.5), p(0.82, 0.5)], stroke);
        }
        IconKind::Save => {
            let body = Rect::from_min_max(p(0.16, 0.16), p(0.84, 0.84));
            painter.rect_stroke(body, 1.5, stroke, egui::StrokeKind::Middle);
            let top = Rect::from_min_max(p(0.28, 0.16), p(0.68, 0.42));
            painter.rect_stroke(top, 0.5, stroke, egui::StrokeKind::Middle);
            let bottom = Rect::from_min_max(p(0.28, 0.56), p(0.72, 0.84));
            painter.rect_stroke(bottom, 0.5, stroke, egui::StrokeKind::Middle);
        }
        IconKind::RemoveTag => {
            let pts = [
                p(0.18, 0.22),
                p(0.52, 0.22),
                p(0.76, 0.46),
                p(0.50, 0.72),
                p(0.18, 0.48),
            ];
            painter.add(egui::Shape::closed_line(pts.to_vec(), stroke));
            painter.line_segment([p(0.62, 0.62), p(0.86, 0.86)], stroke);
            painter.line_segment([p(0.86, 0.62), p(0.62, 0.86)], stroke);
        }
        IconKind::ReadTag => {
            let doc = Rect::from_min_max(p(0.20, 0.16), p(0.80, 0.84));
            painter.rect_stroke(doc, 1.2, stroke, egui::StrokeKind::Middle);
            painter.line_segment([p(0.32, 0.36), p(0.68, 0.36)], stroke);
            painter.line_segment([p(0.32, 0.54), p(0.60, 0.54)], stroke);
            painter.line_segment([p(0.50, 0.64), p(0.50, 0.88)], stroke);
            painter.line_segment([p(0.36, 0.74), p(0.50, 0.88)], stroke);
            painter.line_segment([p(0.64, 0.74), p(0.50, 0.88)], stroke);
        }
        IconKind::Undo => {
            // Curved arrow left
            painter.line_segment([p(0.20, 0.40), p(0.64, 0.40)], stroke);
            painter.line_segment([p(0.64, 0.40), p(0.78, 0.54)], stroke);
            painter.line_segment([p(0.78, 0.54), p(0.78, 0.72)], stroke);
            painter.line_segment([p(0.78, 0.72), p(0.36, 0.72)], stroke);
            painter.line_segment([p(0.20, 0.40), p(0.36, 0.24)], stroke);
            painter.line_segment([p(0.20, 0.40), p(0.36, 0.56)], stroke);
        }
        IconKind::Redo => {
            painter.line_segment([p(0.80, 0.40), p(0.36, 0.40)], stroke);
            painter.line_segment([p(0.36, 0.40), p(0.22, 0.54)], stroke);
            painter.line_segment([p(0.22, 0.54), p(0.22, 0.72)], stroke);
            painter.line_segment([p(0.22, 0.72), p(0.64, 0.72)], stroke);
            painter.line_segment([p(0.80, 0.40), p(0.64, 0.24)], stroke);
            painter.line_segment([p(0.80, 0.40), p(0.64, 0.56)], stroke);
        }
        IconKind::Revert => {
            painter.circle_stroke(c, s * 0.30, stroke);
            painter.line_segment([p(0.18, 0.32), p(0.34, 0.22)], stroke);
            painter.line_segment([p(0.18, 0.32), p(0.32, 0.46)], stroke);
        }
        IconKind::Search => {
            let center = p(0.42, 0.42);
            painter.circle_stroke(center, s * 0.24, stroke);
            painter.line_segment([p(0.60, 0.60), p(0.84, 0.84)], stroke);
        }
        IconKind::Filter => {
            let pts = [
                p(0.16, 0.22),
                p(0.84, 0.22),
                p(0.58, 0.54),
                p(0.58, 0.82),
                p(0.42, 0.74),
                p(0.42, 0.54),
            ];
            painter.add(egui::Shape::closed_line(pts.to_vec(), stroke));
        }
        IconKind::TagPanel => {
            let outer = Rect::from_min_max(p(0.14, 0.20), p(0.86, 0.80));
            painter.rect_stroke(outer, 1.2, stroke, egui::StrokeKind::Middle);
            painter.line_segment([p(0.42, 0.20), p(0.42, 0.80)], stroke);
            painter.line_segment([p(0.22, 0.36), p(0.34, 0.36)], stroke);
            painter.line_segment([p(0.22, 0.50), p(0.34, 0.50)], stroke);
            painter.line_segment([p(0.22, 0.64), p(0.34, 0.64)], stroke);
        }
        IconKind::ExtendedTags => {
            let box_r = Rect::from_min_max(p(0.16, 0.20), p(0.84, 0.80));
            painter.rect_stroke(box_r, 1.2, stroke, egui::StrokeKind::Middle);
            painter.line_segment([p(0.28, 0.38), p(0.72, 0.38)], stroke);
            painter.line_segment([p(0.28, 0.52), p(0.72, 0.52)], stroke);
            painter.line_segment([p(0.28, 0.66), p(0.58, 0.66)], stroke);
        }
        IconKind::Playlist => {
            painter.line_segment([p(0.18, 0.28), p(0.68, 0.28)], stroke);
            painter.line_segment([p(0.18, 0.50), p(0.58, 0.50)], stroke);
            painter.line_segment([p(0.18, 0.72), p(0.50, 0.72)], stroke);
            painter.line_segment([p(0.74, 0.28), p(0.74, 0.72)], stroke);
            painter.circle_filled(p(0.66, 0.74), s * 0.09, color);
        }
        IconKind::Export => {
            painter.line_segment([p(0.18, 0.56), p(0.18, 0.82)], stroke);
            painter.line_segment([p(0.18, 0.82), p(0.82, 0.82)], stroke);
            painter.line_segment([p(0.82, 0.82), p(0.82, 0.56)], stroke);
            painter.line_segment([p(0.50, 0.62), p(0.50, 0.18)], stroke);
            painter.line_segment([p(0.32, 0.36), p(0.50, 0.18)], stroke);
            painter.line_segment([p(0.68, 0.36), p(0.50, 0.18)], stroke);
        }
        IconKind::Refresh => {
            painter.line_segment([p(0.22, 0.42), p(0.36, 0.22)], stroke);
            painter.line_segment([p(0.36, 0.22), p(0.76, 0.22)], stroke);
            painter.line_segment([p(0.76, 0.22), p(0.82, 0.36)], stroke);
            painter.line_segment([p(0.82, 0.36), p(0.66, 0.38)], stroke);
            painter.line_segment([p(0.78, 0.58), p(0.64, 0.78)], stroke);
            painter.line_segment([p(0.64, 0.78), p(0.24, 0.78)], stroke);
            painter.line_segment([p(0.24, 0.78), p(0.18, 0.64)], stroke);
            painter.line_segment([p(0.18, 0.64), p(0.34, 0.62)], stroke);
        }
        IconKind::Play => {
            let pts = vec![p(0.26, 0.20), p(0.80, 0.50), p(0.26, 0.80)];
            painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
        }
        IconKind::Pause => {
            let left = Rect::from_min_max(p(0.24, 0.20), p(0.42, 0.80));
            let right = Rect::from_min_max(p(0.58, 0.20), p(0.76, 0.80));
            painter.rect_filled(left, 1.0, color);
            painter.rect_filled(right, 1.0, color);
        }
        IconKind::Stop => {
            let sq = Rect::from_min_max(p(0.24, 0.24), p(0.76, 0.76));
            painter.rect_filled(sq, 1.5, color);
        }
        IconKind::TagToFile => {
            let left = Rect::from_min_max(p(0.14, 0.26), p(0.42, 0.74));
            painter.rect_stroke(left, 1.0, stroke, egui::StrokeKind::Middle);
            painter.line_segment([p(0.48, 0.50), p(0.82, 0.50)], stroke);
            painter.line_segment([p(0.68, 0.34), p(0.84, 0.50)], stroke);
            painter.line_segment([p(0.68, 0.66), p(0.84, 0.50)], stroke);
        }
        IconKind::FileToTag => {
            let right = Rect::from_min_max(p(0.58, 0.26), p(0.86, 0.74));
            painter.rect_stroke(right, 1.0, stroke, egui::StrokeKind::Middle);
            painter.line_segment([p(0.16, 0.50), p(0.52, 0.50)], stroke);
            painter.line_segment([p(0.38, 0.34), p(0.52, 0.50)], stroke);
            painter.line_segment([p(0.38, 0.66), p(0.52, 0.50)], stroke);
        }
        IconKind::FileToFile => {
            let r1 = Rect::from_min_max(p(0.14, 0.22), p(0.44, 0.62));
            let r2 = Rect::from_min_max(p(0.56, 0.38), p(0.86, 0.78));
            painter.rect_stroke(r1, 0.8, stroke, egui::StrokeKind::Middle);
            painter.rect_stroke(r2, 0.8, stroke, egui::StrokeKind::Middle);
            painter.line_segment([p(0.48, 0.44), p(0.62, 0.30)], stroke);
        }
        IconKind::TextToTag => {
            painter.line_segment([p(0.16, 0.28), p(0.52, 0.28)], stroke);
            painter.line_segment([p(0.16, 0.48), p(0.52, 0.48)], stroke);
            painter.line_segment([p(0.16, 0.68), p(0.44, 0.68)], stroke);
            painter.line_segment([p(0.56, 0.50), p(0.84, 0.50)], stroke);
            painter.line_segment([p(0.70, 0.34), p(0.84, 0.50)], stroke);
            painter.line_segment([p(0.70, 0.66), p(0.84, 0.50)], stroke);
        }
        IconKind::TagToTag => {
            painter.line_segment([p(0.20, 0.36), p(0.78, 0.36)], stroke);
            painter.line_segment([p(0.64, 0.22), p(0.78, 0.36)], stroke);
            painter.line_segment([p(0.80, 0.64), p(0.22, 0.64)], stroke);
            painter.line_segment([p(0.36, 0.78), p(0.22, 0.64)], stroke);
        }
        IconKind::Actions => {
            // Geometric "Aa" glyph matching classic Actions icon
            painter.line_segment([p(0.16, 0.76), p(0.32, 0.24)], stroke);
            painter.line_segment([p(0.32, 0.24), p(0.48, 0.76)], stroke);
            painter.line_segment([p(0.22, 0.58), p(0.42, 0.58)], stroke);
            painter.circle_stroke(p(0.70, 0.62), s * 0.14, stroke);
            painter.line_segment([p(0.84, 0.48), p(0.84, 0.76)], stroke);
        }
        IconKind::Globe => {
            painter.circle_stroke(c, s * 0.34, stroke);
            painter.line_segment([p(0.16, 0.50), p(0.84, 0.50)], stroke);
            painter.line_segment([p(0.50, 0.16), p(0.50, 0.84)], stroke);
            painter.add(egui::Shape::ellipse_stroke(
                c,
                vec2(s * 0.17, s * 0.34),
                stroke,
            ));
        }
        IconKind::Bolt => {
            let pts = vec![
                p(0.56, 0.14),
                p(0.26, 0.54),
                p(0.48, 0.54),
                p(0.42, 0.86),
                p(0.74, 0.44),
                p(0.52, 0.44),
            ];
            painter.add(egui::Shape::closed_line(pts, stroke));
        }
        IconKind::Hash => {
            painter.line_segment([p(0.36, 0.18), p(0.30, 0.82)], stroke);
            painter.line_segment([p(0.70, 0.18), p(0.64, 0.82)], stroke);
            painter.line_segment([p(0.18, 0.38), p(0.82, 0.38)], stroke);
            painter.line_segment([p(0.16, 0.62), p(0.80, 0.62)], stroke);
        }
        IconKind::Options => {
            painter.circle_stroke(c, s * 0.22, stroke);
            for (dx, dy) in [
                (0.0, -0.34),
                (0.0, 0.34),
                (-0.34, 0.0),
                (0.34, 0.0),
                (-0.24, -0.24),
                (0.24, 0.24),
                (-0.24, 0.24),
                (0.24, -0.24),
            ] {
                let p1 = pos2(c.x + dx * s * 0.68, c.y + dy * s * 0.68);
                let p2 = pos2(c.x + dx * s * 0.96, c.y + dy * s * 0.96);
                painter.line_segment([p1, p2], stroke);
            }
        }
        IconKind::Explorer => {
            let pts = [
                p(0.12, 0.26),
                p(0.36, 0.26),
                p(0.44, 0.36),
                p(0.84, 0.36),
                p(0.84, 0.76),
                p(0.12, 0.76),
            ];
            painter.add(egui::Shape::closed_line(pts.to_vec(), stroke));
            painter.line_segment([p(0.48, 0.60), p(0.74, 0.44)], stroke);
            painter.line_segment([p(0.60, 0.44), p(0.74, 0.44)], stroke);
            painter.line_segment([p(0.74, 0.44), p(0.72, 0.56)], stroke);
        }
        IconKind::Columns => {
            let r1 = Rect::from_min_max(p(0.14, 0.20), p(0.34, 0.80));
            let r2 = Rect::from_min_max(p(0.40, 0.20), p(0.60, 0.80));
            let r3 = Rect::from_min_max(p(0.66, 0.20), p(0.86, 0.80));
            painter.rect_stroke(r1, 1.0, stroke, egui::StrokeKind::Middle);
            painter.rect_stroke(r2, 1.0, stroke, egui::StrokeKind::Middle);
            painter.rect_stroke(r3, 1.0, stroke, egui::StrokeKind::Middle);
        }
        IconKind::ThemeDark => {
            painter.circle_stroke(c, s * 0.30, stroke);
            painter.circle_filled(p(0.60, 0.42), s * 0.16, color);
        }
        IconKind::ThemeLight => {
            painter.circle_stroke(c, s * 0.18, stroke);
            for (dx, dy) in [
                (0.0, -0.34),
                (0.0, 0.34),
                (-0.34, 0.0),
                (0.34, 0.0),
                (-0.24, -0.24),
                (0.24, 0.24),
                (-0.24, 0.24),
                (0.24, -0.24),
            ] {
                let p1 = pos2(c.x + dx * s * 0.72, c.y + dy * s * 0.72);
                let p2 = pos2(c.x + dx * s, c.y + dy * s);
                painter.line_segment([p1, p2], stroke);
            }
        }
        IconKind::ThemeSystem => {
            let mon = Rect::from_min_max(p(0.16, 0.20), p(0.84, 0.68));
            painter.rect_stroke(mon, 1.5, stroke, egui::StrokeKind::Middle);
            painter.line_segment([p(0.50, 0.68), p(0.50, 0.82)], stroke);
            painter.line_segment([p(0.32, 0.82), p(0.68, 0.82)], stroke);
        }
        IconKind::ArrowUp => {
            painter.line_segment([p(0.50, 0.80), p(0.50, 0.22)], stroke);
            painter.line_segment([p(0.26, 0.46), p(0.50, 0.22)], stroke);
            painter.line_segment([p(0.74, 0.46), p(0.50, 0.22)], stroke);
        }
        IconKind::ArrowDown => {
            painter.line_segment([p(0.50, 0.20), p(0.50, 0.78)], stroke);
            painter.line_segment([p(0.26, 0.54), p(0.50, 0.78)], stroke);
            painter.line_segment([p(0.74, 0.54), p(0.50, 0.78)], stroke);
        }
        IconKind::Warning => {
            let pts = vec![p(0.50, 0.16), p(0.86, 0.82), p(0.14, 0.82)];
            painter.add(egui::Shape::closed_line(pts, stroke));
            painter.line_segment([p(0.50, 0.40), p(0.50, 0.62)], stroke);
            painter.circle_filled(p(0.50, 0.72), s * 0.06, color);
        }
        IconKind::DirtyDot => {
            painter.circle_filled(c, s * 0.24, color);
        }
        IconKind::Clear => {
            painter.line_segment([p(0.24, 0.24), p(0.76, 0.76)], stroke);
            painter.line_segment([p(0.76, 0.24), p(0.24, 0.76)], stroke);
        }
        IconKind::Edit => {
            painter.line_segment([p(0.20, 0.80), p(0.32, 0.60)], stroke);
            painter.line_segment([p(0.32, 0.60), p(0.72, 0.20)], stroke);
            painter.line_segment([p(0.72, 0.20), p(0.82, 0.30)], stroke);
            painter.line_segment([p(0.82, 0.30), p(0.42, 0.70)], stroke);
            painter.line_segment([p(0.42, 0.70), p(0.20, 0.80)], stroke);
        }
        IconKind::Duplicate => {
            let back = Rect::from_min_max(p(0.18, 0.16), p(0.64, 0.64));
            let front = Rect::from_min_max(p(0.36, 0.34), p(0.82, 0.84));
            painter.rect_stroke(back, 1.0, stroke, egui::StrokeKind::Middle);
            painter.rect_filled(front, 1.0, Color32::TRANSPARENT);
            painter.rect_stroke(front, 1.0, stroke, egui::StrokeKind::Middle);
        }
    }
}

pub fn draw_inline_icon(ui: &mut egui::Ui, icon: IconKind, size: f32, color: Color32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    if ui.is_rect_visible(rect) {
        paint_icon(ui.painter(), rect, icon, color);
    }
    resp
}

pub fn icon_button(
    ui: &mut egui::Ui,
    icon: IconKind,
    label: &str,
    enabled: bool,
    highlight: bool,
) -> egui::Response {
    ui.add_enabled_ui(enabled, |ui| {
        let icon_size = 13.0;
        let pad = ui.spacing().button_padding;
        let font_id = egui::TextStyle::Button.resolve(ui.style());
        let galley = ui.painter().layout_no_wrap(
            label.to_string(),
            font_id,
            if highlight {
                ui.visuals().strong_text_color()
            } else {
                ui.visuals().text_color()
            },
        );
        let desired = vec2(
            pad.x * 2.0 + icon_size + if label.is_empty() { 0.0 } else { 5.0 + galley.size().x },
            (galley.size().y + pad.y * 2.0).max(icon_size + pad.y * 2.0),
        );
        let (rect, resp) = ui.allocate_exact_size(desired, egui::Sense::click());
        if ui.is_rect_visible(rect) {
            let visuals = ui.style().interact(&resp);
            let bg = if highlight && enabled && !resp.hovered() {
                ui.visuals().selection.bg_fill.gamma_multiply(0.45)
            } else {
                visuals.weak_bg_fill
            };
            ui.painter().rect(
                rect,
                visuals.corner_radius,
                bg,
                visuals.bg_stroke,
                egui::StrokeKind::Middle,
            );
            let icon_rect = Rect::from_min_size(
                pos2(rect.min.x + pad.x, rect.center().y - icon_size * 0.5),
                Vec2::splat(icon_size),
            );
            let fg = if enabled {
                visuals.text_color()
            } else {
                ui.visuals().weak_text_color()
            };
            paint_icon(ui.painter(), icon_rect, icon, fg);
            if !label.is_empty() {
                let text_pos = pos2(
                    icon_rect.max.x + 5.0,
                    rect.center().y - galley.size().y * 0.5,
                );
                ui.painter().galley(text_pos, galley, fg);
            }
        }
        resp
    })
    .inner
}

/// Compact icon-only toolbar button with optional small counter badge.
pub fn compact_icon_button(
    ui: &mut egui::Ui,
    icon: IconKind,
    enabled: bool,
    highlight: bool,
    badge: Option<&str>,
) -> egui::Response {
    ui.add_enabled_ui(enabled, |ui| {
        let icon_size = 14.0;
        let pad_x = 5.0;
        let pad_y = 4.0;
        let font_id = egui::FontId::proportional(10.0);
        let badge_galley = badge.map(|b| {
            ui.painter()
                .layout_no_wrap(b.to_string(), font_id, ui.visuals().strong_text_color())
        });
        let badge_w = badge_galley.as_ref().map_or(0.0, |g| g.size().x + 3.0);
        let desired = vec2(pad_x * 2.0 + icon_size + badge_w, icon_size + pad_y * 2.0);
        let (rect, resp) = ui.allocate_exact_size(desired, egui::Sense::click());
        if ui.is_rect_visible(rect) {
            let visuals = ui.style().interact(&resp);
            let bg = if highlight && enabled && !resp.hovered() {
                ui.visuals().selection.bg_fill.gamma_multiply(0.45)
            } else {
                visuals.weak_bg_fill
            };
            ui.painter().rect(
                rect,
                visuals.corner_radius,
                bg,
                visuals.bg_stroke,
                egui::StrokeKind::Middle,
            );
            let icon_rect = Rect::from_min_size(
                pos2(rect.min.x + pad_x, rect.center().y - icon_size * 0.5),
                Vec2::splat(icon_size),
            );
            let fg = if enabled {
                visuals.text_color()
            } else {
                ui.visuals().weak_text_color()
            };
            paint_icon(ui.painter(), icon_rect, icon, fg);
            if let Some(g) = badge_galley {
                let text_pos = pos2(icon_rect.max.x + 2.5, rect.center().y - g.size().y * 0.5);
                ui.painter().galley(text_pos, g, fg);
            }
        }
        resp
    })
    .inner
}

pub fn small_icon_button(ui: &mut egui::Ui, icon: IconKind, enabled: bool) -> egui::Response {
    ui.add_enabled_ui(enabled, |ui| {
        let size = vec2(20.0, 18.0);
        let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
        if ui.is_rect_visible(rect) {
            let visuals = ui.style().interact(&resp);
            ui.painter().rect(
                rect,
                visuals.corner_radius,
                visuals.weak_bg_fill,
                visuals.bg_stroke,
                egui::StrokeKind::Middle,
            );
            let fg = if enabled {
                visuals.text_color()
            } else {
                ui.visuals().weak_text_color()
            };
            paint_icon(ui.painter(), rect.shrink(3.0), icon, fg);
        }
        resp
    })
    .inner
}

