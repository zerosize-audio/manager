//! Bluebox's look, inverted: the same fonts, spaced monospace captions, outlined buttons,
//! capsules with a status dot and an orange accent, in black on a white page, or in the
//! dark theme light on near-black.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Pos2, Rect,
    Sense, Stroke, StrokeKind, Vec2, pos2, text::LayoutJob, vec2,
};

/// The colours of one theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub bg: Color32,
    pub fg: Color32,
    pub fg2: Color32,
    pub muted: Color32,
    pub accent: Color32,
    /// The accent for text, adjusted to read on `bg`.
    pub accent_text: Color32,
}

/// Black on white.
pub const LIGHT: Palette = Palette {
    bg: Color32::from_rgb(0xff, 0xff, 0xff),
    fg: Color32::from_rgb(0x0a, 0x0a, 0x0c),
    fg2: Color32::from_rgb(0x3c, 0x3f, 0x46),
    muted: Color32::from_rgb(0x8c, 0x90, 0x98),
    accent: Color32::from_rgb(0xff, 0x7a, 0x3d),
    // Bluebox's orange, deepened to read on white.
    accent_text: Color32::from_rgb(0xd9, 0x4f, 0x12),
};

/// Light on near-black, as Bluebox itself.
pub const DARK: Palette = Palette {
    bg: Color32::from_rgb(0x10, 0x11, 0x14),
    fg: Color32::from_rgb(0xec, 0xee, 0xf2),
    fg2: Color32::from_rgb(0xb4, 0xb8, 0xc0),
    muted: Color32::from_rgb(0x7a, 0x7f, 0x89),
    accent: Color32::from_rgb(0xff, 0x7a, 0x3d),
    // Lifted a little to read on near-black.
    accent_text: Color32::from_rgb(0xff, 0x8c, 0x55),
};

static DARK_ON: AtomicBool = AtomicBool::new(false);

/// The palette in use.
pub fn palette() -> Palette {
    if DARK_ON.load(Ordering::Relaxed) {
        DARK
    } else {
        LIGHT
    }
}

pub fn bg() -> Color32 {
    palette().bg
}
pub fn fg() -> Color32 {
    palette().fg
}
pub fn fg2() -> Color32 {
    palette().fg2
}
pub fn muted() -> Color32 {
    palette().muted
}
pub fn accent() -> Color32 {
    palette().accent
}
pub fn accent_text() -> Color32 {
    palette().accent_text
}

/// Every button and capsule is this tall, centred on the rect its caller lays out.
pub const BUTTON_H: f32 = 36.0;
/// How far below the line's middle the middle of capital letters falls, per point of font
/// size, on the monospace font.
pub const CAP_DROP: f32 = 0.058;

/// An opaque colour `a` of the way from the page to the ink.
pub fn ink(a: f32) -> Color32 {
    let (b, f) = (bg(), fg());
    let m = |b: u8, i: u8| (f32::from(b) + (f32::from(i) - f32::from(b)) * a).round() as u8;
    Color32::from_rgb(m(b.r(), f.r()), m(b.g(), f.g()), m(b.b(), f.b()))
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
    ctx.style_mut(|s| {
        s.spacing.scroll.bar_width = 6.0;
        s.spacing.scroll.floating = true;
    });
    set_dark(ctx, false);
}

/// Switches between the light and the dark palette, for the painter and for egui's own
/// widgets (scroll bars, text fields).
pub fn set_dark(ctx: &egui::Context, dark: bool) {
    let was = DARK_ON.swap(dark, Ordering::Relaxed);
    if was == dark && ctx.style().visuals.panel_fill == bg() {
        return;
    }
    let mut v = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    v.panel_fill = bg();
    v.window_fill = bg();
    v.override_text_color = Some(fg());
    v.extreme_bg_color = ink(0.04);
    v.selection.bg_fill = accent().linear_multiply(0.5);
    v.text_cursor.stroke = st(1.5, fg());
    ctx.set_visuals(v);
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
            .layout_job(job(s, size, fg(), mono, spacing, f32::INFINITY))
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
            fg()
        } else {
            fg2()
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
            self.painter().circle_filled(dot, DOT_R, accent());
        } else {
            self.painter().circle_stroke(dot, DOT_R, st(1.0, muted()));
        }
        self.text(
            pos2(left + 2.0 * DOT_R + GAP, rect.center().y + 12.0 * CAP_DROP),
            Align2::LEFT_CENTER,
            label,
            12.0,
            if on { fg() } else { fg2() },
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
                p.line_segment([pos2(x0, y), pos2(x, y)], st(2.0, accent()));
                p.circle_filled(pos2(x, y), 5.0, fg());
            }
            None => {
                let w = (x1 - x0) * 0.2;
                let t = (time * 0.6).fract() as f32;
                let a = x0 + (x1 - x0 + w) * t - w;
                p.line_segment(
                    [pos2(a.max(x0), y), pos2((a + w).min(x1), y)],
                    st(2.0, accent()),
                );
            }
        }
    }

    /// A small status dot: filled in the accent, filled in ink, or an outline.
    pub fn dot(&self, c: Pos2, kind: Dot) {
        match kind {
            Dot::Accent => {
                self.painter().circle_filled(c, 4.0, accent());
            }
            Dot::Ink => {
                self.painter().circle_filled(c, 4.0, fg2());
            }
            Dot::Empty => {
                self.painter().circle_stroke(c, 4.0, st(1.0, muted()));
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
        assert_eq!(ink(0.0), bg());
        assert_eq!(ink(1.0), fg());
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
