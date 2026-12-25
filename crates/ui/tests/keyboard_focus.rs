//! Keyboard window tests: each control is a Tab stop, Shift+Tab leaves it and
//! comes back, Enter or Space on a focused button runs its action, and controls
//! that are disabled or hidden are skipped by Tab.

use std::{cell::Cell, cell::RefCell, rc::Rc};

use gpui_kit::{
    App, AppContext as _, Context, Entity, ParentElement, Render, TestAppContext,
    VisualTestContext, Window, base::Root, div, px, size,
};
use ui::components::{
    AgentPanel, ApprovalCard, ApprovalRequest, ApprovalState, DiffContent, ModeMenu,
    PermissionMode, ProviderSettings, RiskClass, RunStatus, RunToolbarAction, RunToolbarFocus,
    render_run_controls,
};

mod common;
use common::*;

// ---------- Mode menu ----------

struct ModeMenuHarness {
    menu: Entity<ModeMenu>,
}

impl Render for ModeMenuHarness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui_kit::IntoElement {
        self.menu.clone()
    }
}

fn open_mode_menu(cx: &mut TestAppContext) -> (Entity<ModeMenu>, &mut VisualTestContext) {
    setup(cx);
    let mut menu: Option<Entity<ModeMenu>> = None;
    let (_, visual) = cx.add_window_view(|window, cx| {
        let entity = cx.new(|cx| ModeMenu::new(PermissionMode::Ask, cx));
        menu = Some(entity.clone());
        Root::new(cx.new(|_| ModeMenuHarness { menu: entity }), window, cx)
    });
    visual.simulate_resize(size(px(900.0), px(600.0)));
    settle(visual);
    (menu.expect("menu created"), visual)
}

#[gpui_kit::test]
fn mode_menu_trigger_is_a_tab_stop(cx: &mut TestAppContext) {
    let (menu, cx) = open_mode_menu(cx);
    let trigger = cx.update(|_, app| menu.read(app).trigger_focus().clone());
    assert!(tab_reaches(cx, &trigger), "Tab reaches the mode trigger");
    shift_tab_round_trip(cx, &trigger, false);
}

#[gpui_kit::test]
fn enter_on_mode_trigger_opens_the_menu(cx: &mut TestAppContext) {
    let (menu, cx) = open_mode_menu(cx);
    let trigger = cx.update(|_, app| menu.read(app).trigger_focus().clone());
    focus_on(cx, &trigger);
    press(cx, "enter");
    assert!(cx.update(|_, app| menu.read(app).is_open()));
}

// ---------- Provider settings ----------

struct ProviderHarness {
    settings: Entity<ProviderSettings>,
}

impl Render for ProviderHarness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui_kit::IntoElement {
        self.settings.clone()
    }
}

fn open_provider_settings(
    cx: &mut TestAppContext,
) -> (Entity<ProviderSettings>, &mut VisualTestContext) {
    setup(cx);
    let mut settings: Option<Entity<ProviderSettings>> = None;
    let (_, visual) = cx.add_window_view(|window, cx| {
        let entity = cx.new(|cx| ProviderSettings::new(window, cx));
        settings = Some(entity.clone());
        Root::new(cx.new(|_| ProviderHarness { settings: entity }), window, cx)
    });
    visual.simulate_resize(size(px(900.0), px(600.0)));
    settle(visual);
    (settings.expect("settings created"), visual)
}

#[gpui_kit::test]
fn provider_save_is_a_tab_stop(cx: &mut TestAppContext) {
    let (settings, cx) = open_provider_settings(cx);
    let save = cx.update(|_, app| settings.read(app).save_focus().clone());
    assert!(
        !tab_reaches(cx, &save),
        "Save with nothing to save is not a Tab stop"
    );
    // Save is a stop only when there is something to save.
    cx.update(|window, app| {
        let model = settings.read(app).model_input().clone();
        model.update(app, |input, cx| input.set_value("a-model", window, cx));
    });
    settle(cx);
    assert!(tab_reaches(cx, &save), "Tab reaches Save");
    shift_tab_round_trip(cx, &save, false);
}

#[gpui_kit::test]
fn provider_test_and_remove_are_skipped_without_a_key(cx: &mut TestAppContext) {
    let (settings, cx) = open_provider_settings(cx);
    let (test, remove) = cx.update(|_, app| {
        let s = settings.read(app);
        (s.test_focus().clone(), s.remove_focus().clone())
    });
    assert!(!tab_reaches(cx, &test), "disabled Test is not a Tab stop");
    assert!(
        !tab_reaches(cx, &remove),
        "disabled Remove is not a Tab stop"
    );
}

// ---------- Agent panel ----------

struct AgentHarness {
    panel: Entity<AgentPanel>,
}

impl Render for AgentHarness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui_kit::IntoElement {
        self.panel.clone()
    }
}

fn open_agent_panel(
    cx: &mut TestAppContext,
    opened: Rc<Cell<u32>>,
) -> (Entity<AgentPanel>, &mut VisualTestContext) {
    setup(cx);
    let mut panel: Option<Entity<AgentPanel>> = None;
    let (_, visual) = cx.add_window_view(|window, cx| {
        let entity = cx.new(|cx| AgentPanel::new(window, cx));
        let counter = opened.clone();
        entity.update(cx, |p, cx| {
            p.set_on_open_settings(move |_, _| counter.set(counter.get() + 1), cx);
        });
        panel = Some(entity.clone());
        Root::new(cx.new(|_| AgentHarness { panel: entity }), window, cx)
    });
    visual.simulate_resize(size(px(900.0), px(600.0)));
    settle(visual);
    (panel.expect("panel created"), visual)
}

#[gpui_kit::test]
fn agent_settings_is_a_tab_stop_and_enter_opens_it(cx: &mut TestAppContext) {
    let opened = Rc::new(Cell::new(0));
    let (panel, cx) = open_agent_panel(cx, opened.clone());
    let model_button = cx.update(|_, app| {
        panel
            .read(app)
            .model_menu()
            .read(app)
            .trigger_focus()
            .clone()
    });
    assert!(
        tab_reaches(cx, &model_button),
        "Tab reaches the model button"
    );
    shift_tab_round_trip(cx, &model_button, true);
    focus_on(cx, &model_button);
    // Enter opens the model menu. End moves to its "Provider settings" row, and Enter opens it.
    press(cx, "enter");
    press(cx, "end");
    press(cx, "enter");
    assert_eq!(
        opened.get(),
        1,
        "Enter on Provider settings in the model menu opens it"
    );
}

#[gpui_kit::test]
fn agent_panel_itself_is_a_tab_stop(cx: &mut TestAppContext) {
    let (panel, cx) = open_agent_panel(cx, Rc::new(Cell::new(0)));
    let panel_focus = cx.update(|_, app| panel.read(app).panel_focus().clone());
    assert!(tab_reaches(cx, &panel_focus), "Tab reaches the agent panel");
}

#[gpui_kit::test]
fn agent_send_is_skipped_while_the_input_is_empty(cx: &mut TestAppContext) {
    let (panel, cx) = open_agent_panel(cx, Rc::new(Cell::new(0)));
    let send = cx.update(|_, app| panel.read(app).send_focus().clone());
    assert!(!tab_reaches(cx, &send), "disabled Send is not a Tab stop");
}

// ---------- Run toolbar ----------

struct RunHarness {
    focus: RunToolbarFocus,
    status: RunStatus,
    fired: Rc<RefCell<Vec<RunToolbarAction>>>,
}

impl Render for RunHarness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui_kit::IntoElement {
        let fired = self.fired.clone();
        div().child(render_run_controls(
            &self.status,
            &self.focus,
            move |action, _: &mut App| {
                fired.borrow_mut().push(action);
            },
        ))
    }
}

fn open_run_toolbar(
    cx: &mut TestAppContext,
    fired: Rc<RefCell<Vec<RunToolbarAction>>>,
) -> (RunToolbarFocus, &mut VisualTestContext) {
    setup(cx);
    let mut focus: Option<RunToolbarFocus> = None;
    let (_, visual) = cx.add_window_view(|window, cx| {
        let handles = RunToolbarFocus::new(cx);
        focus = Some(handles.clone());
        let _ = window;
        Root::new(
            cx.new(|_| RunHarness {
                focus: handles,
                status: RunStatus::idle(),
                fired,
            }),
            window,
            cx,
        )
    });
    visual.simulate_resize(size(px(900.0), px(600.0)));
    settle(visual);
    (focus.expect("focus created"), visual)
}

#[gpui_kit::test]
fn run_button_is_a_tab_stop_and_enter_runs(cx: &mut TestAppContext) {
    let fired = Rc::new(RefCell::new(Vec::new()));
    let (focus, cx) = open_run_toolbar(cx, fired.clone());
    assert!(tab_reaches(cx, &focus.run), "Tab reaches Run");
    shift_tab_round_trip(cx, &focus.run, false);
    focus_on(cx, &focus.run);
    press(cx, "enter");
    assert_eq!(fired.borrow().as_slice(), &[RunToolbarAction::Run]);
}

#[gpui_kit::test]
fn disabled_pause_and_stop_are_skipped_when_idle(cx: &mut TestAppContext) {
    let (focus, cx) = open_run_toolbar(cx, Rc::new(RefCell::new(Vec::new())));
    assert!(
        !tab_reaches(cx, &focus.pause),
        "disabled Pause is not a Tab stop"
    );
    assert!(
        !tab_reaches(cx, &focus.stop),
        "disabled Stop is not a Tab stop"
    );
}

// ---------- Approval card ----------

fn read_request() -> ApprovalRequest {
    ApprovalRequest {
        id: "req-1".to_owned(),
        action: "Read a file".to_owned(),
        changes_files: false,
        files: Vec::new(),
        arguments: Vec::new(),
        diff: DiffContent::None,
        risk: RiskClass::Read,
        state: ApprovalState::Pending,
        incomplete_reason: None,
    }
}

fn open_approval(cx: &mut TestAppContext) -> (Entity<ApprovalCard>, &mut VisualTestContext) {
    setup(cx);
    let mut card: Option<Entity<ApprovalCard>> = None;
    let (_, visual) = cx.add_window_view(|window, cx| {
        let entity = cx.new(|cx| ApprovalCard::new(read_request(), cx));
        card = Some(entity.clone());
        Root::new(entity, window, cx)
    });
    visual.simulate_resize(size(px(900.0), px(600.0)));
    settle(visual);
    (card.expect("card created"), visual)
}

#[gpui_kit::test]
fn approval_card_itself_is_a_tab_stop(cx: &mut TestAppContext) {
    let (card, cx) = open_approval(cx);
    let card_focus = cx.update(|_, app| card.read(app).card_focus().clone());
    assert!(
        tab_reaches(cx, &card_focus),
        "Tab reaches the approval card"
    );
}

#[gpui_kit::test]
fn approval_refuse_is_a_tab_stop(cx: &mut TestAppContext) {
    let (card, cx) = open_approval(cx);
    let refuse = cx.update(|_, app| card.read(app).refuse_focus().clone());
    assert!(tab_reaches(cx, &refuse), "Tab reaches Refuse");
    shift_tab_round_trip(cx, &refuse, true);
}

#[gpui_kit::test]
fn approval_allow_is_skipped_once_decided(cx: &mut TestAppContext) {
    let (card, cx) = open_approval(cx);
    let allow = cx.update(|_, app| card.read(app).allow_focus().clone());
    let mut settled = read_request();
    settled.state = ApprovalState::Allowed;
    cx.update(|_, app| {
        card.update(app, |c, cx| c.set_request(settled, cx));
    });
    settle(cx);
    assert!(!tab_reaches(cx, &allow), "decided Allow is not a Tab stop");
}

#[gpui_kit::test]
fn approval_session_grant_is_skipped_for_read_risk(cx: &mut TestAppContext) {
    let (card, cx) = open_approval(cx);
    let session = cx.update(|_, app| card.read(app).session_focus().clone());
    assert!(
        !tab_reaches(cx, &session),
        "hidden session grant is not a Tab stop"
    );
}

#[gpui_kit::test]
fn approval_allow_is_a_tab_stop_when_pending(cx: &mut TestAppContext) {
    let (card, cx) = open_approval(cx);
    let allow = cx.update(|_, app| card.read(app).allow_focus().clone());
    assert!(tab_reaches(cx, &allow), "Tab reaches Allow");
}
