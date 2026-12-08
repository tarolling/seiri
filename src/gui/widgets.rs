use super::theme::{self, Palette};
use eframe::egui;
use egui::{
    Align, Align2, Color32, CornerRadius, FontId, Layout, Rect, Response, RichText, Role, Sense,
    Stroke, StrokeKind, Ui, WidgetInfo, collapsing_header::CollapsingState, pos2, vec2,
};
use egui_phosphor::regular as icons;

pub const ACTIVITY_BAR_WIDTH: f32 = 48.0;
pub const STATUS_BAR_HEIGHT: f32 = 22.0;
pub const TAB_BAR_HEIGHT: f32 = 35.0;
pub const ROW_HEIGHT: f32 = 22.0;
/// Horizontal space each tree level is indented by.
pub const TREE_INDENT: f32 = 12.0;
const ICON_SIZE: f32 = 16.0;

/// Leading glyph of a [`list_row`], drawn in its own color.
#[derive(Clone, Copy)]
pub struct RowIcon<'a> {
    pub glyph: &'a str,
    pub color: Color32,
}

/// Icon button in the activity bar, with an accent bar marking the active view.
pub fn activity_button(ui: &mut Ui, glyph: &str, selected: bool, label: &str) -> Response {
    let p = Palette::of(ui.ctx());
    let (rect, response) =
        ui.allocate_exact_size(vec2(ACTIVITY_BAR_WIDTH, ACTIVITY_BAR_WIDTH), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, label));

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        if selected {
            painter.rect_filled(
                Rect::from_min_size(rect.min, vec2(2.0, rect.height())),
                0.0,
                p.accent,
            );
        }
        let color = if selected || response.hovered() {
            p.fg_strong
        } else {
            p.fg_muted
        };
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            glyph,
            theme::icon_font(22.0),
            color,
        );
    }
    response.on_hover_text(label)
}

/// Title row of a side bar or panel: an uppercase label with optional trailing actions.
pub fn pane_title(ui: &mut Ui, title: &str, actions: impl FnOnce(&mut Ui)) {
    let p = Palette::of(ui.ctx());
    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), TAB_BAR_HEIGHT),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.add_space(12.0);
            ui.label(
                RichText::new(title.to_uppercase())
                    .font(FontId::proportional(11.0))
                    .color(p.fg_muted),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(6.0);
                actions(ui);
            });
        },
    );
}

/// Collapsible side bar section with a chevron, an uppercase semibold title, and an
/// optional count badge.
pub fn section<R>(
    ui: &mut Ui,
    id_salt: &str,
    title: &str,
    count: Option<usize>,
    default_open: bool,
    body: impl FnOnce(&mut Ui) -> R,
) -> Option<R> {
    let p = Palette::of(ui.ctx());
    let id = ui.make_persistent_id(("section", id_salt));
    let mut state = CollapsingState::load_with_default_open(ui.ctx(), id, default_open);

    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    let open = state.is_open();
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, open, title));
    if response.clicked() {
        state.toggle(ui);
    }

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        if response.hovered() {
            painter.rect_filled(rect, 0.0, p.hover_bg);
        }
        let chevron = if open {
            icons::CARET_DOWN
        } else {
            icons::CARET_RIGHT
        };
        painter.text(
            pos2(rect.left() + 12.0, rect.center().y),
            Align2::CENTER_CENTER,
            chevron,
            theme::icon_font(12.0),
            p.fg,
        );
        painter.text(
            pos2(rect.left() + 22.0, rect.center().y),
            Align2::LEFT_CENTER,
            title.to_uppercase(),
            theme::semibold(11.0),
            p.fg,
        );
        if let Some(count) = count {
            badge(
                ui,
                rect.right_center() - vec2(10.0, 0.0),
                &count.to_string(),
            );
        }
    }

    let body = state.show_body_unindented(ui, |ui| {
        ui.add_space(2.0);
        let inner = body(ui);
        ui.add_space(6.0);
        inner
    });
    body.map(|inner| inner.inner)
}

/// Rounded count badge right-aligned at `right_center`.
fn badge(ui: &Ui, right_center: egui::Pos2, text: &str) {
    let p = Palette::of(ui.ctx());
    let painter = ui.painter();
    let galley = painter.layout_no_wrap(text.to_owned(), FontId::proportional(11.0), p.fg_strong);
    let size = vec2((galley.size().x + 10.0).max(18.0), 16.0);
    let rect = Rect::from_min_size(right_center - vec2(size.x, size.y / 2.0), size);
    painter.rect_filled(rect, CornerRadius::same(8), p.badge_bg);
    painter.galley(rect.center() - galley.size() / 2.0, galley, p.fg_strong);
}

/// Full-width selectable row used for tree items and lists.
///
/// `chevron` draws an expand/collapse caret (`Some(open)`) before the icon.
pub fn list_row(
    ui: &mut Ui,
    depth: usize,
    chevron: Option<bool>,
    icon: Option<RowIcon<'_>>,
    label: &str,
    trailing: Option<&str>,
    selected: bool,
) -> Response {
    let p = Palette::of(ui.ctx());
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, label));

    if ui.is_rect_visible(rect) {
        let painter = ui.painter_at(rect);
        if selected {
            painter.rect_filled(rect, 0.0, p.selection_bg);
        } else if response.hovered() {
            painter.rect_filled(rect, 0.0, p.hover_bg);
        }

        let mut x = rect.left() + 8.0 + depth as f32 * TREE_INDENT;
        let y = rect.center().y;

        // Indent guides, as in VS Code's tree views.
        for level in 0..depth {
            let guide_x = rect.left() + 8.0 + level as f32 * TREE_INDENT + 6.0;
            painter.line_segment(
                [pos2(guide_x, rect.top()), pos2(guide_x, rect.bottom())],
                Stroke::new(1.0, p.panel_border),
            );
        }

        if let Some(open) = chevron {
            let glyph = if open {
                icons::CARET_DOWN
            } else {
                icons::CARET_RIGHT
            };
            painter.text(
                pos2(x + 6.0, y),
                Align2::CENTER_CENTER,
                glyph,
                theme::icon_font(12.0),
                p.fg,
            );
        }
        x += ICON_SIZE;

        if let Some(icon) = icon {
            painter.text(
                pos2(x + ICON_SIZE / 2.0, y),
                Align2::CENTER_CENTER,
                icon.glyph,
                theme::icon_font(15.0),
                icon.color,
            );
            x += ICON_SIZE + 4.0;
        }

        let mut text_right = rect.right() - 8.0;
        if let Some(trailing) = trailing {
            let trailing_rect = painter.text(
                pos2(text_right, y),
                Align2::RIGHT_CENTER,
                trailing,
                FontId::proportional(11.0),
                p.fg_muted,
            );
            text_right = trailing_rect.left() - 8.0;
        }

        let label_color = if selected { p.fg_strong } else { p.fg };
        painter
            .with_clip_rect(Rect::from_x_y_ranges(x..=text_right, rect.y_range()))
            .text(
                pos2(x, y),
                Align2::LEFT_CENTER,
                label,
                FontId::proportional(13.0),
                label_color,
            );
    }
    response
}

/// Two-column `key  value` row; the value is right-aligned.
pub fn property_row(ui: &mut Ui, key: &str, value: impl Into<RichText>) {
    let p = Palette::of(ui.ctx());
    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), ROW_HEIGHT - 2.0),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.add_space(22.0);
            ui.label(RichText::new(key).color(p.fg_muted));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(10.0);
                ui.label(value.into().color(p.fg));
            });
        },
    );
}

/// Muted explanatory text indented to line up with section rows.
pub fn hint(ui: &mut Ui, text: &str) {
    let p = Palette::of(ui.ctx());
    egui::Frame::NONE
        .inner_margin(egui::Margin {
            left: 22,
            right: 10,
            top: 2,
            bottom: 2,
        })
        .show(ui, |ui| {
            ui.label(RichText::new(text).small().color(p.fg_muted));
        });
}

/// Clickable status bar item with an optional leading icon.
pub fn status_item(ui: &mut Ui, glyph: Option<&str>, text: &str, tooltip: &str) -> Response {
    let p = Palette::of(ui.ctx());
    let painter = ui.painter();
    let icon = glyph.map(|glyph| {
        painter.layout_no_wrap(glyph.to_owned(), theme::icon_font(13.0), p.statusbar_fg)
    });
    let label = (!text.is_empty()).then(|| {
        painter.layout_no_wrap(text.to_owned(), FontId::proportional(12.0), p.statusbar_fg)
    });
    let gap = if icon.is_some() && label.is_some() {
        4.0
    } else {
        0.0
    };
    let content_width = icon.as_ref().map_or(0.0, |g| g.size().x)
        + gap
        + label.as_ref().map_or(0.0, |g| g.size().x);

    let size = vec2(content_width + 16.0, STATUS_BAR_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, tooltip));

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        if response.hovered() {
            painter.rect_filled(rect, 0.0, p.statusbar_hover);
        }
        let mut x = rect.left() + 8.0;
        for galley in [icon, label].into_iter().flatten() {
            let width = galley.size().x;
            let y = rect.center().y - galley.size().y / 2.0;
            painter.galley(pos2(x, y), galley, p.statusbar_fg);
            x += width + gap;
        }
    }
    response.on_hover_text(tooltip)
}

/// Square icon button for toolbars; `active` renders it as a toggled-on option.
pub fn icon_button(ui: &mut Ui, glyph: &str, active: bool, label: &str) -> Response {
    let p = Palette::of(ui.ctx());
    let (rect, response) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, active, label));

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        if active {
            painter.rect_filled(rect, CornerRadius::same(4), p.selection_bg);
            painter.rect_stroke(
                rect,
                CornerRadius::same(4),
                Stroke::new(1.0, p.focus_border),
                StrokeKind::Inside,
            );
        } else if response.hovered() {
            painter.rect_filled(rect, CornerRadius::same(4), p.hover_bg);
        }
        let color = if active || response.hovered() {
            p.fg_strong
        } else {
            p.fg
        };
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            glyph,
            theme::icon_font(16.0),
            color,
        );
    }
    response.on_hover_text(label)
}

/// Single-line search field styled like a VS Code input box.
pub fn search_field(ui: &mut Ui, id_salt: &str, text: &mut String, hint_text: &str) -> Response {
    let p = Palette::of(ui.ctx());
    let id = ui.make_persistent_id(("search_field", id_salt));
    let focused = ui.ctx().memory(|mem| mem.has_focus(id));
    let border = if focused {
        p.focus_border
    } else {
        p.input_border
    };

    egui::Frame::NONE
        .fill(p.input_bg)
        .stroke(Stroke::new(1.0, border))
        .corner_radius(CornerRadius::same(2))
        .inner_margin(egui::Margin::symmetric(6, 3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(icons::MAGNIFYING_GLASS)
                        .font(theme::icon_font(13.0))
                        .color(p.fg_muted),
                );
                ui.add(
                    egui::TextEdit::singleline(text)
                        .id(id)
                        .frame(egui::Frame::NONE)
                        .hint_text(hint_text)
                        .desired_width(f32::INFINITY),
                )
            })
            .inner
        })
        .inner
}

/// Small rounded label tinted with `color`.
pub fn chip(ui: &mut Ui, text: &str, color: Color32) -> Response {
    let p = Palette::of(ui.ctx());
    let galley =
        ui.painter()
            .layout_no_wrap(text.to_owned(), FontId::proportional(11.0), p.fg_strong);
    let size = galley.size() + vec2(14.0, 6.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(9), color.gamma_multiply(0.25));
        painter.rect_stroke(
            rect,
            CornerRadius::same(9),
            Stroke::new(1.0, color.gamma_multiply(0.7)),
            StrokeKind::Inside,
        );
        painter.galley(rect.center() - galley.size() / 2.0, galley, p.fg_strong);
    }
    response
}
