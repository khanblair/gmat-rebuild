//! Small shared pieces of the interface: the rounded panel, the buttons, the segmented
//! control, section captions and status dots. Sizes follow the prototype.

use std::rc::Rc;

use gpui_kit::{
    App, Div, ElementId, FontWeight, Global, Hsla, InteractiveElement as _, IntoElement,
    ParentElement, Role, ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled,
    Window, canvas,
    component::{
        ActiveTheme as _, Sizable as _, Size,
        button::{Button, ButtonVariants as _},
        h_flex,
    },
    div, px, transparent_black,
};

use crate::icons::Glyph;
use crate::theme::AppExtraColors;
use crate::tokens::{CONTROL_HEIGHT, RADIUS_CARD, RADIUS_CONTROL, ROW_HEIGHT};

/// Outline and tree rows in the compact density.
const COMPACT_ROW_HEIGHT: f32 = 22.0;

/// The display choices of Settings that components read while they render. The app sets the
/// global; without one the defaults apply.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DisplayPrefs {
    pub compact: bool,
    pub editor_font_size: f32,
    pub line_numbers: bool,
    /// Whether the chat shows the collapsed thinking row.
    pub thinking_rows: bool,
}

impl Default for DisplayPrefs {
    fn default() -> Self {
        Self {
            compact: false,
            editor_font_size: 13.0,
            line_numbers: true,
            thinking_rows: true,
        }
    }
}

impl Global for DisplayPrefs {}

pub fn display_prefs(cx: &App) -> DisplayPrefs {
    cx.try_global::<DisplayPrefs>().copied().unwrap_or_default()
}

/// Height of an outline or tree row in the chosen density.
pub fn row_height(cx: &App) -> f32 {
    if display_prefs(cx).compact {
        COMPACT_ROW_HEIGHT
    } else {
        ROW_HEIGHT
    }
}

/// The sidebar's one scroll position. The trees inside it use it to keep the keyboard row in
/// view.
#[derive(Debug, Clone, Default)]
pub struct OutlineScroll(pub ScrollHandle);

impl Global for OutlineScroll {}

/// An invisible layer for a row: when it is drawn outside the sidebar's view, the sidebar
/// scrolls so the row shows. Add it to the row once, when the keyboard moves there.
pub fn reveal_row(cx: &App) -> Option<impl IntoElement + use<>> {
    let scroll = cx.try_global::<OutlineScroll>()?.0.clone();
    Some(
        canvas(
            move |bounds, window, cx| {
                let view = scroll.bounds();
                let mut offset = scroll.offset();
                // The layer sits inside the row's one pixel border.
                let (top, bottom) = (bounds.top() - px(1.0), bounds.bottom() + px(1.0));
                if top < view.top() {
                    offset.y += view.top() - top;
                } else if bottom > view.bottom() {
                    offset.y -= bottom - view.bottom();
                } else {
                    return;
                }
                scroll.set_offset(offset);
                // A refresh asked for while a frame is drawn is dropped, so ask after it.
                window.defer(cx, |window, _| window.refresh());
            },
            |_, (), _, _| {},
        )
        .absolute()
        .size_full(),
    )
}

/// The window color behind the panels.
pub fn ground(cx: &App) -> Hsla {
    AppExtraColors::global(cx).map_or(cx.theme().muted, |extra| extra.ground)
}

/// A rounded, bordered panel on the ground color.
pub fn panel(cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .min_w_0()
        .min_h_0()
        .overflow_hidden()
        .bg(cx.theme().background)
        .border_1()
        .border_color(cx.theme().border)
        .rounded(px(RADIUS_CARD))
}

/// An uppercase section caption, 11 px and semibold.
pub fn cap(text: impl AsRef<str>, cx: &App) -> Div {
    div()
        .text_size(px(11.0))
        .line_height(px(16.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(cx.theme().muted_foreground)
        .child(SharedString::from(text.as_ref().to_uppercase()))
}

/// A round status dot.
pub fn dot(color: Hsla, size: f32) -> Div {
    div()
        .flex_none()
        .size(px(size))
        .rounded(px(size / 2.0))
        .bg(color)
}

/// A 28 px button with a bordered face. Add `.primary()` or `.ghost()` for the other two
/// looks. The label is drawn at 13 px and also names the button.
pub fn btn(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    text_button(id, label.into(), 13.0, CONTROL_HEIGHT).px(px(12.0))
}

/// A button like [`btn`] at another height and text size.
pub fn text_button(
    id: impl Into<ElementId>,
    label: SharedString,
    text_size: f32,
    height: f32,
) -> Button {
    Button::new(id)
        .with_size(Size::Large)
        .h(px(height))
        .px(px(8.0))
        .rounded(px(RADIUS_CONTROL))
        .accessibility_label(label.clone())
        .child(
            div()
                .text_size(px(text_size))
                .font_weight(FontWeight::NORMAL)
                .whitespace_nowrap()
                .child(label),
        )
}

/// A square 28 px button that shows one icon. `name` is its accessible name and tooltip.
pub fn icon_button(
    id: impl Into<ElementId>,
    glyph: Glyph,
    icon_size: f32,
    name: impl Into<SharedString>,
) -> Button {
    let name = name.into();
    Button::new(id)
        .with_size(Size::Large)
        .size(px(CONTROL_HEIGHT))
        .px(px(0.0))
        .rounded(px(RADIUS_CONTROL))
        .accessibility_label(name.clone())
        .tooltip(name)
        .child(glyph.icon(icon_size))
}

/// One choice of a [`segmented`] control.
pub struct Segment {
    pub label: SharedString,
    pub icon: Option<Glyph>,
    /// Extra text after the label, such as a count.
    pub count: Option<SharedString>,
}

impl Segment {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            icon: None,
            count: None,
        }
    }

    pub fn icon(mut self, glyph: Glyph) -> Self {
        self.icon = Some(glyph);
        self
    }

    pub fn count(mut self, count: impl Into<SharedString>) -> Self {
        self.count = Some(count.into());
        self
    }
}

/// A row of choices with one selected, on a tinted track. `on_select` gets the index.
pub fn segmented(
    id: &'static str,
    segments: Vec<Segment>,
    selected: usize,
    on_select: impl Fn(usize, &mut Window, &mut App) + 'static,
    cx: &App,
) -> impl IntoElement {
    let on_select = Rc::new(on_select);
    let theme = cx.theme();
    h_flex()
        .id(id)
        .role(Role::RadioGroup)
        .flex_none()
        .p(px(2.0))
        .gap(px(2.0))
        .rounded(px(8.0))
        .bg(theme.muted)
        .children(segments.into_iter().enumerate().map(move |(ix, segment)| {
            let on = ix == selected;
            let color = if on {
                theme.foreground
            } else {
                theme.muted_foreground
            };
            let line = if on {
                theme.border
            } else {
                transparent_black()
            };
            let pick = on_select.clone();
            Button::new((id, ix))
                .ghost()
                .with_size(Size::Large)
                .h(px(24.0))
                .px(px(10.0))
                .rounded(px(RADIUS_CONTROL))
                .border_1()
                .border_color(line)
                .bg(if on {
                    theme.background
                } else {
                    transparent_black()
                })
                .accessibility_label(segment.label.clone())
                .on_click(move |_, window, cx| pick(ix, window, cx))
                .child(
                    h_flex()
                        .gap(px(4.0))
                        .items_center()
                        .text_size(px(12.0))
                        .text_color(color)
                        .children(segment.icon.map(|glyph| glyph.icon(14.0)))
                        .child(segment.label)
                        .children(segment.count.map(|count| {
                            div()
                                .font_family(theme.mono_font_family.clone())
                                .text_size(px(11.0))
                                .child(count)
                        })),
                )
        }))
}
