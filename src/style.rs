//! Bluebox's look, inverted: the same fonts, spaced monospace captions, outlined buttons,
//! capsules with a status dot and an orange accent, in black on a white page.

use std::sync::Arc;

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Pos2, Rect,
    Sense, Stroke, StrokeKind, Vec2, pos2, text::LayoutJob, vec2,
};

pub const BG: Color32 = Color32::from_rgb(0xff, 0xff, 0xff);
pub const INK: Color32 = Color32::from_rgb(0x0a, 0x0a, 0x0c);
pub const INK2: Color32 = Color32::from_rgb(0x3c, 0x3f, 0x46);
pub const MUTED: Color32 = Color32::from_rgb(0x8c, 0x90, 0x98);
pub const ACCENT: Color32 = Color32::from_rgb(0xff, 0x7a, 0x3d);
/// The accent for text: Bluebox's orange, deepened to read on white.
pub const ACCENT_TEXT: Color32 = Color32::from_rgb(0xd9, 0x4f, 0x12);

/// Every button and capsule is this tall, centred on the rect its caller lays out.
pub const BUTTON_H: f32 = 36.0;
/// How far below the line's middle the middle of capital letters falls, per point of font
/// size, on the monospace font.
pub const CAP_DROP: f32 = 0.058;

/// An opaque colour `a` of the way from the page to the ink.
pub fn ink(a: f32) -> Color32 {
    let m = |b: u8, i: u8| (f32::from(b) + (f32::from(i) - f32::from(b)) * a).round() as u8;
    Color32::from_rgb(m(BG.r(), INK.r()), m(BG.g(), INK.g()), m(BG.b(), INK.b()))
}

pub fn st(width: f32, color: Color32) -> Stroke {
    Stroke::new(width, color)
}

pub fn button_rect(rect: Rect) -> Rect {
    Rect::from_center_size(rect.center(), vec2(rect.width(), BUTTON_H))
}

pub fn setup(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "geist".into(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/Geist-VariableFont_wght.ttf"
        ))),
    );
    fonts.font_data.insert(
        "geist-mono".into(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/GeistMono-VariableFont_wght.ttf"
        ))),
    );
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "geist".into());
    fonts
        .families
        .entry(FontFamily::Monospace)
        .or_default()
        .insert(0, "geist-mono".into());
    ctx.set_fonts(fonts);
    ctx.set_visuals(egui::Visuals::light());
    ctx.style_mut(|s| {
        s.visuals.panel_fill = BG;
        s.visuals.window_fill = BG;
        s.visuals.override_text_color = Some(INK);
        s.visuals.extreme_bg_color = ink(0.04);
        s.visuals.selection.bg_fill = ACCENT.linear_multiply(0.5);
        s.visuals.text_cursor.stroke = st(1.5, INK);
        s.spacing.scroll.bar_width = 6.0;
        s.spacing.scroll.floating = true;
    });
}

fn job(s: &str, size: f32, color: Color32, mono: bool, spacing: f32, wrap: f32) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.append(
        s,
        0.0,
        egui::TextFormat {
            font_id: if mono {
                FontId::monospace(size)
            } else {
                FontId::proportional(size)
            },
            color,
            extra_letter_spacing: spacing,
            line_height: (!mono).then_some(size * 1.45),
            ..Default::default()
        },
    );
    job.wrap.max_width = wrap;
    job
}

/// Painting helpers over one `Ui`.
pub struct Cx<'a> {
    pub ui: &'a mut egui::Ui,
}

impl Cx<'_> {
    pub fn painter(&self) -> &egui::Painter {
        self.ui.painter()
    }

    pub fn text(
        &self,
        pos: Pos2,
        align: Align2,
        s: &str,
        size: f32,
        color: Color32,
        mono: bool,
        spacing: f32,
    ) -> Rect {
        let galley = self
            .painter()
            .layout_job(job(s, size, color, mono, spacing, f32::INFINITY));
        let rect = align.anchor_size(pos, galley.size());
        self.painter().galley(rect.min, galley, color);
        rect
    }

    /// One line of text no wider than `max_width`: what does not fit is cut with an
    /// ellipsis, and nothing is drawn when there is no room at all.
    pub fn text_fit(
        &self,
        pos: Pos2,
        align: Align2,
        s: &str,
        size: f32,
        color: Color32,
        mono: bool,
        spacing: f32,
        max_width: f32,
    ) -> Rect {
        if max_width < size {
            return Rect::from_min_size(pos, egui::Vec2::ZERO);
        }
        let mut j = job(s, size, color, mono, spacing, max_width);
        j.wrap.max_rows = 1;
        j.wrap.break_anywhere = true;
        j.wrap.overflow_character = Some('…');
        let galley = self.painter().layout_job(j);
        let rect = align.anchor_size(pos, galley.size());
        self.painter().galley(rect.min, galley, color);
        rect
    }

    /// Wrapped body text from the top-left corner, cut to `max_lines`.
    pub fn paragraph(
        &self,
        pos: Pos2,
        s: &str,
        size: f32,
        color: Color32,
        width: f32,
        max_lines: usize,
    ) -> Rect {
        let mut j = job(s, size, color, false, 0.0, width);
        j.wrap.max_rows = max_lines;
        let galley = self.painter().layout_job(j);
        let rect = Rect::from_min_size(pos, galley.size());
        self.painter().galley(pos, galley, color);
        rect
    }

    pub fn text_width(&self, s: &str, size: f32, mono: bool, spacing: f32) -> f32 {
        self.painter()
            .layout_job(job(s, size, INK, mono, spacing, f32::INFINITY))
            .size()
            .x
    }

    /// A spaced monospace caption, Bluebox's label style.
    pub fn caption(&self, pos: Pos2, s: &str, color: Color32) -> Rect {
        self.text(pos, Align2::LEFT_TOP, s, 13.0, color, true, 3.0)
    }

    pub fn hline(&self, x0: f32, x1: f32, y: f32) {
        self.painter()
            .line_segment([pos2(x0, y), pos2(x1, y)], st(1.0, ink(0.16)));
    }

    /// An outlined text button; true when clicked. A disabled one is drawn faint and takes
    /// no clicks.
    pub fn button(
        &mut self,
        rect: Rect,
        label: &str,
        strong: bool,
        enabled: bool,
        id: impl std::hash::Hash,
    ) -> bool {
        let rect = button_rect(rect);
        let sense = if enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let r = self.ui.interact(rect, egui::Id::new(id), sense);
        let border = if !enabled {
            ink(0.15)
        } else if r.hovered() {
            ink(0.85)
        } else if strong {
            ink(0.7)
        } else {
            ink(0.35)
        };
        if enabled && r.hovered() {
            self.ui
                .ctx()
                .set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        self.painter().rect_stroke(
            rect,
            CornerRadius::same(3),
            st(1.0, border),
            StrokeKind::Inside,
        );
        if enabled && r.is_pointer_button_down_on() {
            self.painter()
                .rect_filled(rect, CornerRadius::same(3), ink(0.06));
        }
        let color = if !enabled {
            ink(0.3)
        } else if strong {
            INK
        } else {
            INK2
        };
        self.text(
            rect.center() + vec2(0.0, 13.0 * CAP_DROP),
            Align2::CENTER_CENTER,
            label,
            13.0,
            color,
            true,
            3.0,
        );
        enabled && r.clicked()
    }

    /// A rounded capsule with a status dot; true when clicked.
    pub fn capsule(&mut self, rect: Rect, label: &str, on: bool, id: impl std::hash::Hash) -> bool {
        const DOT_R: f32 = 4.0;
        const GAP: f32 = 10.0;
        let rect = button_rect(rect);
        let r = self.ui.interact(rect, egui::Id::new(id), Sense::click());
        let border = if r.hovered() {
            ink(0.85)
        } else if on {
            ink(0.6)
        } else {
            ink(0.35)
        };
        if r.hovered() {
            self.ui
                .ctx()
                .set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        self.painter().rect_stroke(
            rect,
            CornerRadius::same((BUTTON_H / 2.0) as u8),
            st(1.0, border),
            StrokeKind::Inside,
        );
        let label_w = self.text_width(label, 12.0, true, 2.0);
        let left = rect.center().x - (2.0 * DOT_R + GAP + label_w) / 2.0;
        let dot = pos2(left + DOT_R, rect.center().y + 12.0 * CAP_DROP);
        if on {
            self.painter().circle_filled(dot, DOT_R, ACCENT);
        } else {
            self.painter().circle_stroke(dot, DOT_R, st(1.0, MUTED));
        }
        self.text(
            pos2(left + 2.0 * DOT_R + GAP, rect.center().y + 12.0 * CAP_DROP),
            Align2::LEFT_CENTER,
            label,
            12.0,
            if on { INK } else { INK2 },
            true,
            2.0,
        );
        r.clicked()
    }

    /// A capsule's width for `label`.
    pub fn capsule_width(&self, label: &str) -> f32 {
        self.text_width(label, 12.0, true, 2.0) + 2.0 * 4.0 + 10.0 + 44.0
    }

    /// A button's width for `label`.
    pub fn button_width(&self, label: &str) -> f32 {
        self.text_width(label, 13.0, true, 3.0) + 40.0
    }

    /// Bluebox's slider line as a progress bar: a faint track, the done part in the accent
    /// and a dot at its end. `None` is an unknown amount: a short segment sweeps along.
    pub fn progress(&self, x0: f32, x1: f32, y: f32, f: Option<f32>, time: f64) {
        let p = self.painter();
        p.line_segment([pos2(x0, y), pos2(x1, y)], st(1.0, ink(0.2)));
        match f {
            Some(f) => {
                let x = x0 + (x1 - x0) * f.clamp(0.0, 1.0);
                p.line_segment([pos2(x0, y), pos2(x, y)], st(2.0, ACCENT));
                p.circle_filled(pos2(x, y), 5.0, INK);
            }
            None => {
                let w = (x1 - x0) * 0.2;
                let t = (time * 0.6).fract() as f32;
                let a = x0 + (x1 - x0 + w) * t - w;
                p.line_segment(
                    [pos2(a.max(x0), y), pos2((a + w).min(x1), y)],
                    st(2.0, ACCENT),
                );
            }
        }
    }

    /// A small status dot: filled in the accent, filled in ink, or an outline.
    pub fn dot(&self, c: Pos2, kind: Dot) {
        match kind {
            Dot::Accent => {
                self.painter().circle_filled(c, 4.0, ACCENT);
            }
            Dot::Ink => {
                self.painter().circle_filled(c, 4.0, INK2);
            }
            Dot::Empty => {
                self.painter().circle_stroke(c, 4.0, st(1.0, MUTED));
            }
        }
    }
}

#[derive(Clone, Copy)]
pub enum Dot {
    Accent,
    Ink,
    Empty,
}

/// The part of a `size` picture that fills a `tile` without stretching: the full width
/// and its top part when the picture is taller, the middle when it is wider.
pub fn cover_uv(size: Vec2, tile: Vec2) -> Rect {
    let (pa, ta) = (size.x / size.y, tile.x / tile.y);
    if pa > ta {
        let w = ta / pa;
        Rect::from_min_max(pos2(0.5 - w / 2.0, 0.0), pos2(0.5 + w / 2.0, 1.0))
    } else {
        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, pa / ta))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ink_runs_from_the_page_to_black() {
        assert_eq!(ink(0.0), BG);
        assert_eq!(ink(1.0), INK);
        assert!(ink(0.5).r() < 140 && ink(0.5).r() > 120);
    }

    #[test]
    fn cover_crops_without_stretching() {
        let tile = vec2(352.0, 200.0);
        // A 4:3 picture keeps its full width and loses its bottom.
        let uv = cover_uv(vec2(1600.0, 1200.0), tile);
        assert_eq!(uv.min, pos2(0.0, 0.0));
        assert!((uv.max.y - (4.0 / 3.0) / (352.0 / 200.0)).abs() < 1e-5);
        // A panorama keeps its full height, centred.
        let uv = cover_uv(vec2(3520.0, 1000.0), tile);
        assert!((uv.width() - 0.5).abs() < 1e-5 && (uv.center().x - 0.5).abs() < 1e-5);
        assert!((uv.height() - 1.0).abs() < 1e-5);
    }
}
