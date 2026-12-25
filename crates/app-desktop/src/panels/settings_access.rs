//! The Providers and Permissions sections of Settings.

use std::rc::Rc;

use gpui_kit::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, Styled as _,
    component::{ActiveTheme as _, Sizable as _, button::Button, h_flex, v_flex},
    div, px,
};
use ui::components::{
    AgentPanelEvent, ChangeRule, PermissionMode, RemoveAllowance, render_settings_permissions,
};
use ui::kit::{Segment, cap, segmented};
use ui::tokens::{RADIUS_CARD, TYPE_DENSE_SIZE};

use super::settings_controls::{hint, rows};
use crate::shell::MainWindow;

/// The providers view, which holds its own state and scrolls by itself.
pub(crate) fn providers_page(view: &MainWindow) -> AnyElement {
    div()
        .size_full()
        .min_h_0()
        .child(view.provider_settings().clone())
        .into_any_element()
}

/// The mode in use, what is allowed for this session, and the saved rule for each action. Each
/// change goes to the agent panel, as the chat box's own menus send it.
pub(crate) fn permissions_page(view: &MainWindow, cx: &mut Context<MainWindow>) -> AnyElement {
    rows()
        .gap(px(20.0))
        .child(mode_block(view, cx))
        .child(allowance_block(view, cx))
        .child(rules_block(view, cx))
        .into_any_element()
}

fn block(title: &'static str, cx: &mut Context<MainWindow>) -> gpui_kit::Div {
    v_flex().w_full().gap(px(6.0)).child(cap(title, cx))
}

fn mode_block(view: &MainWindow, cx: &mut Context<MainWindow>) -> gpui_kit::Div {
    let shell = cx.entity().downgrade();
    let mode = view.agent.mode;
    let choices = PermissionMode::ALL
        .iter()
        .map(|mode| Segment::new(mode.label()))
        .collect();
    let control = segmented(
        "settings-mode",
        choices,
        mode.index(),
        move |ix, _, cx| {
            if let Some(mode) = PermissionMode::ALL.get(ix).copied() {
                let _ = shell.update(cx, |this, cx| this.choose_permission_mode(mode, cx));
            }
        },
        cx,
    )
    .into_any_element();
    let mut description = hint(mode.description(), cx);
    if mode == PermissionMode::Bypass {
        description = description.text_color(cx.theme().danger);
    }
    block("Mode", cx)
        .child(h_flex().w_full().child(control))
        .child(description)
}

fn allowance_block(view: &MainWindow, cx: &mut Context<MainWindow>) -> gpui_kit::Div {
    let allowances = &view.agent.permissions.rows.allowances;
    if allowances.is_empty() {
        let empty = hint(
            "Nothing yet. \"Allow edits for this session\" on an approval card adds a line here.",
            cx,
        );
        return block("Allowed for this session", cx).child(empty);
    }
    let panel = view.agent_panel().clone();
    let remove: RemoveAllowance = Rc::new(move |key, _, cx| {
        panel.update(cx, |_, cx| {
            cx.emit(AgentPanelEvent::RemoveSessionAllowance { key });
        });
    });
    let border = cx.theme().border;
    let lines: Vec<AnyElement> = allowances
        .iter()
        .map(|row| {
            let (key, remove) = (row.key, Rc::clone(&remove));
            h_flex()
                .w_full()
                .items_center()
                .gap(px(10.0))
                .px(px(12.0))
                .py(px(8.0))
                .border_1()
                .border_color(border)
                .rounded(px(RADIUS_CARD))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(div().child(row.title))
                        .child(div().text_size(px(TYPE_DENSE_SIZE)).child(row.detail)),
                )
                .child(
                    Button::new(format!("settings-allow-remove-{key}"))
                        .small()
                        .label("Remove")
                        .accessibility_label(row.remove_label)
                        .tooltip(row.remove_label)
                        .on_click(move |_, window, cx| remove(key, window, cx)),
                )
                .into_any_element()
        })
        .collect();
    block("Allowed for this session", cx).children(lines)
}

fn rules_block(
    view: &MainWindow,
    cx: &mut Context<MainWindow>,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    let panel = view.agent_panel().clone();
    let on_change: ChangeRule = Rc::new(move |action, rule, _, cx| {
        panel.update(cx, |_, cx| {
            cx.emit(AgentPanelEvent::RuleChanged { action, rule });
        });
    });
    let rows = &view.agent.permissions.rows;
    if rows.rules.is_empty() && rows.problem.is_none() && view.open_mission_session().is_none() {
        let empty = hint("Open a mission to see and change the saved rules.", cx);
        return block("Saved rules", cx).child(empty).id("settings-rules");
    }
    let table = render_settings_permissions(
        &view.agent.permissions.rows.rules,
        view.agent.permissions.rows.problem.as_deref(),
        on_change,
        cx.theme(),
    )
    .into_any_element();
    let note = hint(
        "A rule can refuse any action, or make an edit action ask or go ahead. No rule loosens \
         external actions, and Read-only and Plan ignore rules that loosen.",
        cx,
    );
    block("Saved rules", cx)
        .child(table)
        .child(note)
        .id("settings-rules")
}
