//! How the model field, its list and the line about the list are drawn.

use std::ops::Range;

use gpui_kit::{
    Anchor, AnyElement, App, Bounds, Context, Div, ElementId, InteractiveElement, IntoElement,
    MouseButton, MouseDownEvent, ParentElement, Pixels, Role, StatefulInteractiveElement as _,
    Styled, TestSupportExt as _, WeakEntity, Window, anchored,
    assets::IconName as LucideIcon,
    component::{
        ActiveTheme as _, ElementExt as _, Sizable as _, Theme,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::{Enter, Escape, MoveDown, MoveUp, SelectAll},
        spinner::Spinner,
        v_flex,
    },
    deferred, div, point,
    prelude::FluentBuilder as _,
    px, uniform_list,
};

use super::{ModelList, ProviderSettings, picker::Row};
use crate::{
    components::{
        provider_settings_model::ProviderEntry, provider_settings_rows::render_text_input,
        safe_text::escape_visible_text,
    },
    tokens::{
        CONTROL_HEIGHT, RADIUS_CONTROL, RADIUS_OVERLAY, SPACE_1, SPACE_2, SPACE_3, TYPE_DENSE_SIZE,
        TYPE_LABEL_SIZE,
    },
};

const VISIBLE_ROWS: usize = 8;
const MENU_MIN_WIDTH: f32 = 420.0;

/// Remembers where the model field is drawn, so the list opens next to it.
fn keep_field_bounds(
    view: &WeakEntity<ProviderSettings>,
    bounds: Bounds<Pixels>,
    above: bool,
    cx: &mut App,
) {
    let _ = view.update(cx, |this, cx| {
        if this.picker.field != bounds || this.picker.above != above {
            this.picker.field = bounds;
            this.picker.above = above;
            cx.notify();
        }
    });
}

impl ProviderSettings {
    pub(super) fn render_model_field(
        &self,
        entry: &ProviderEntry,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = entry.provider.label();
        let input = render_text_input(
            &self.model_input,
            "provider-model-input",
            format!("{name} model"),
            None,
        );
        let weak = cx.entity().downgrade();
        let toggle = Button::new("model-picker-toggle")
            .ghost()
            .icon(LucideIcon::ChevronDown)
            .accessibility_label(format!("Show {name} models"))
            .tab_stop(false)
            // The field needs the focus: typing searches it, and the list takes its keys.
            .on_click(cx.listener(|this, _, window, cx| {
                this.model_input
                    .update(cx, |input, cx| input.focus(window, cx));
                this.open_from_user(window, cx);
            }));
        let row = h_flex()
            .w_full()
            .min_w_0()
            .items_center()
            .gap(px(SPACE_1))
            .child(div().flex_1().min_w_0().child(input))
            .child(toggle)
            .on_prepaint(move |bounds, window, _| {
                let below = window.viewport_size().height - bounds.bottom();
                let above = below < px(CONTROL_HEIGHT * (VISIBLE_ROWS + 2) as f32);
                let weak = weak.clone();
                // A notify during the draw is dropped, so the new place is kept a frame later.
                window.on_next_frame(move |_, cx| keep_field_bounds(&weak, bounds, above, cx));
            });
        Self::take_list_keys(div(), cx)
            .w_full()
            .min_w_0()
            .capture_any_mouse_down(cx.listener(|this, event: &MouseDownEvent, window, cx| {
                if event.button == MouseButton::Left {
                    this.open_from_user(window, cx);
                }
            }))
            .child(row)
            .when(self.picker.open, |field| {
                field.child(self.render_dropdown(entry, theme, cx))
            })
            .into_any_element()
    }

    /// Opens the list and selects the field's text, so the first key starts a new search and
    /// does not add to the model already there.
    fn open_from_user(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.picker.open {
            return;
        }
        self.open_picker(cx);
        // Deferred: a click places the cursor after this runs.
        window.defer(cx, |window, cx| {
            window.dispatch_action(Box::new(SelectAll), cx)
        });
    }

    /// The list takes these keys only while it is open, so Escape still closes Settings.
    fn take_list_keys(field: Div, cx: &mut Context<Self>) -> Div {
        field
            .capture_action(cx.listener(|this, _: &Escape, window, cx| {
                if this.picker.open {
                    this.dismiss_picker(window, cx);
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &MoveDown, window, cx| {
                if this.picker.open {
                    this.move_active(1, cx);
                } else {
                    this.open_from_user(window, cx);
                }
                cx.stop_propagation();
            }))
            .capture_action(cx.listener(|this, _: &MoveUp, _, cx| {
                if this.picker.open {
                    this.move_active(-1, cx);
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &Enter, window, cx| {
                if this.picker.open {
                    this.confirm_active(window, cx);
                    cx.stop_propagation();
                }
            }))
    }

    fn render_dropdown(
        &self,
        entry: &ProviderEntry,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let field = self.picker.field;
        let (anchor, y) = if self.picker.above {
            (Anchor::BottomLeft, field.top() - px(SPACE_2))
        } else {
            (Anchor::TopLeft, field.bottom() + px(SPACE_2))
        };
        let count = self.picker_rows(cx).len();
        let rows = (count > 0).then(|| {
            uniform_list(
                "model-picker-rows",
                count,
                cx.processor(|this, range: Range<usize>, _, cx| this.render_model_rows(range, cx)),
            )
            .track_scroll(&self.picker.scroll)
            .w_full()
            .h(px(CONTROL_HEIGHT * count.min(VISIBLE_ROWS) as f32))
        });
        let menu = v_flex()
            .id("model-picker")
            .test_support()
            .role(Role::ListBox)
            .aria_label(format!("{} models", entry.provider.label()))
            .occlude()
            .w(field.size.width.max(px(MENU_MIN_WIDTH)))
            .p(px(SPACE_2))
            .gap(px(SPACE_1))
            .rounded(px(RADIUS_OVERLAY))
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .shadow_md()
            // A click in the list leaves the focus in the field.
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_mouse_down_out(cx.listener(|this, event: &MouseDownEvent, _, cx| {
                if !this.picker.field.contains(&event.position) {
                    this.picker.open = false;
                    cx.notify();
                }
            }))
            .children(self.render_picker_note(entry, theme, cx))
            .children(rows);

        deferred(
            anchored()
                .anchor(anchor)
                .position(point(field.left(), y))
                .snap_to_window_with_margin(px(SPACE_3))
                .child(menu),
        )
        .with_priority(1)
    }

    /// What the open list says above its rows: no key, loading, the error or no match.
    fn render_picker_note(
        &self,
        entry: &ProviderEntry,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let note = |text: String| {
            div()
                .id("model-picker-note")
                .test_support()
                .role(Role::Status)
                .aria_label(text.clone())
                .px(px(SPACE_2))
                .text_size(px(TYPE_DENSE_SIZE))
                .text_color(theme.muted_foreground)
                .child(text)
        };
        if !entry.has_key {
            return Some(note("Save a key to see the models.".to_owned()).into_any_element());
        }
        match self.model_list(entry.provider) {
            None | Some(ModelList::Loading) => Some(
                h_flex()
                    .gap(px(SPACE_2))
                    .px(px(SPACE_2))
                    .child(Spinner::new().xsmall())
                    .child(note("Loading models...".to_owned()))
                    .into_any_element(),
            ),
            Some(ModelList::Failed(reason)) => {
                Some(self.render_list_error("model-picker-retry", reason, theme, cx))
            }
            Some(ModelList::Loaded(_)) => {
                let listed = self
                    .picker_rows(cx)
                    .iter()
                    .any(|row| matches!(row, Row::Model(_)));
                (!listed).then(|| note("No models found.".to_owned()).into_any_element())
            }
        }
    }

    fn render_list_error(
        &self,
        retry_id: &'static str,
        reason: &str,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let text = format!(
            "Models not listed: {}",
            escape_visible_text(reason.trim()).text
        );
        h_flex()
            .w_full()
            .min_w_0()
            .items_start()
            .gap(px(SPACE_2))
            .child(
                div()
                    .id(ElementId::Name(format!("{retry_id}-reason").into()))
                    .test_support()
                    .role(Role::Alert)
                    .aria_label(text.clone())
                    .flex_1()
                    .min_w_0()
                    .whitespace_normal()
                    .text_size(px(TYPE_LABEL_SIZE))
                    .text_color(theme.danger)
                    .child(text),
            )
            .child(
                Button::new(retry_id)
                    .outline()
                    .small()
                    .label("Retry")
                    .on_click(cx.listener(|this, _, _, cx| this.request_models(true, cx))),
            )
            .into_any_element()
    }

    /// The card's line about the list: how many models the key can use, or why none show.
    pub(super) fn render_models_line(
        &self,
        entry: &ProviderEntry,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !entry.has_key {
            return None;
        }
        let text = match self.model_list(entry.provider)? {
            ModelList::Failed(reason) => {
                return Some(self.render_list_error("model-list-retry", reason, theme, cx));
            }
            ModelList::Loading => "Loading models...".to_owned(),
            ModelList::Loaded(models) => match models.len() {
                0 => "No models listed. Type a model id.".to_owned(),
                count => {
                    let noun = if count == 1 { "model" } else { "models" };
                    format!("{count} {noun} available. Search to choose, or leave it automatic.")
                }
            },
        };
        Some(
            div()
                .id("provider-models-line")
                .test_support()
                .role(Role::Status)
                .aria_label(text.clone())
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(theme.muted_foreground)
                .child(text)
                .into_any_element(),
        )
    }

    fn render_model_rows(&self, range: Range<usize>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let rows = self.picker_rows(cx);
        let theme = cx.theme().clone();
        range
            .filter_map(|ix| Some((ix, rows.get(ix)?)))
            .map(|(ix, row)| {
                let id = row.id().to_owned();
                let shown = escape_visible_text(&id).text;
                let (label, name) = match row {
                    Row::Model(model) => (shown.clone(), model.name.clone()),
                    Row::Typed(_) => (format!("Use \"{shown}\""), None),
                };
                let name = name.map(|name| escape_visible_text(&name).text);
                h_flex()
                    .id(ElementId::Name(format!("model-picker-row-{ix}").into()))
                    .test_support()
                    .role(Role::ListBoxOption)
                    .aria_label(label.clone())
                    .aria_selected(ix == self.picker.active)
                    .w_full()
                    .min_w_0()
                    .h(px(CONTROL_HEIGHT))
                    .px(px(SPACE_3))
                    .gap(px(SPACE_3))
                    .items_center()
                    .rounded(px(RADIUS_CONTROL))
                    .cursor_pointer()
                    .when(ix == self.picker.active, |row| row.bg(theme.list_active))
                    .hover(|style| style.bg(theme.list_hover))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.pick(id.clone(), window, cx);
                    }))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .font_family(theme.mono_font_family.clone())
                            .text_size(px(TYPE_DENSE_SIZE))
                            .text_color(theme.foreground)
                            .child(label),
                    )
                    .children(name.map(|name| {
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(TYPE_LABEL_SIZE))
                            .text_color(theme.muted_foreground)
                            .child(name)
                    }))
                    .into_any_element()
            })
            .collect()
    }
}
