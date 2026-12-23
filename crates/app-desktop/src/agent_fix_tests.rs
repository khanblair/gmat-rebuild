//! Headless window tests verifying P1-09 review fixes.

use std::{cell::RefCell, rc::Rc};

use gpui_kit::{
    AppContext as _, ElementId, Entity, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers,
    ParentElement as _, Render, Styled as _, TestAppContext, VisualTestContext, Window, base::Root,
    div, px, size, test::TestWindowExt as _,
};
use ui::{
    components::{
        AgentEntry, AgentPanelEvent, AgentPanelState, ApprovalCard, ApprovalDecision,
        ApprovalRequest, ApprovalState, DiffContent, RiskClass,
    },
    tokens::{AGENT_PANEL_MIN_WIDTH, SPACE_3, TYPE_CODE_LINE},
};

use crate::{actions, panels::agent_panel::AgentEntryView, shell::MainWindow};

fn open_window(cx: &mut TestAppContext) -> (Entity<MainWindow>, &mut VisualTestContext) {
    cx.executor().allow_parking();
    cx.update(|cx| {
        gpui_kit::init(cx);
        ui::init_theme(cx).expect("embedded theme loads");
        actions::bind_keys(cx);
        cx.set_reduce_motion(true);
    });

    let mut shell: Option<Entity<MainWindow>> = None;
    let (_, visual_cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| MainWindow::new(window, cx));
        shell = Some(view.clone());
        Root::new(view, window, cx)
    });
    visual_cx.simulate_resize(size(px(1280.0), px(800.0)));
    settle(visual_cx);
    (shell.expect("main window created"), visual_cx)
}

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
}

fn press_key(cx: &mut VisualTestContext, key: &'static str) {
    let keystroke = Keystroke::parse(key).expect("valid keystroke");
    cx.simulate_event(KeyDownEvent {
        keystroke: keystroke.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    cx.simulate_event(KeyUpEvent { keystroke });
    settle(cx);
}

fn subscribe_events(
    shell: &Entity<MainWindow>,
    cx: &mut VisualTestContext,
) -> (Rc<RefCell<Vec<AgentPanelEvent>>>, gpui_kit::Subscription) {
    let events = Rc::new(RefCell::new(Vec::new()));
    let captured = events.clone();
    let sub = cx.update(|_, cx| {
        cx.subscribe(shell, move |_, event, _| {
            captured.borrow_mut().push(event.clone());
        })
    });
    (events, sub)
}

fn set_entries(shell: &Entity<MainWindow>, entries: Vec<AgentEntry>, cx: &mut VisualTestContext) {
    cx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            this.set_agent_state(AgentPanelState::Filled(entries), cx);
        });
    });
    settle(cx);
}

fn base_request(id: &str, risk: RiskClass) -> ApprovalRequest {
    ApprovalRequest {
        id: id.to_owned(),
        action: "Edit Hohmann.script".to_owned(),
        changes_files: true,
        files: vec!["missions/Hohmann.script".to_owned()],
        arguments: vec![("mode".to_owned(), "replace".to_owned())],
        diff: DiffContent::Text {
            before: "GMAT Sat.SMA = 7000;\n".to_owned(),
            after: "GMAT Sat.SMA = 7200;\n".to_owned(),
        },
        risk,
        state: ApprovalState::Pending,
        incomplete_reason: None,
    }
}

#[gpui_kit::test]
fn padded_long_diff_line_wraps_into_continuation_rows(cx: &mut TestAppContext) {
    let mut req = base_request("pad-1", RiskClass::Edit);
    let padded = format!("GMAT Sat.SMA = 7200;{}rm_rf_all();", " ".repeat(96));
    req.diff = DiffContent::Text {
        before: "GMAT Sat.SMA = 7000;\n".to_owned(),
        after: format!("{padded}\n"),
    };
    let (card, cx) = open_narrow_card(cx, req);

    let last_row_ix = cx.update(|_, cx| {
        let diff_view = card.read(cx).diff_view().expect("diff view").clone();
        let rows = diff_view.read(cx).rows();
        assert!(rows.len() >= 6, "long line must wrap into multiple rows");
        let added_text: String = rows
            .iter()
            .filter(|r| r.kind == ui::components::DiffLineKind::Added)
            .map(|r| r.text.as_str())
            .collect();
        assert_eq!(added_text, padded);
        assert!(rows.iter().any(|r| r.is_continuation));
        let last = rows.len() - 1;
        diff_view.update(cx, |view, cx| view.scroll_to_row(last, cx));
        last
    });
    settle(cx);

    cx.update(|window, _| {
        let card_bounds = window.find("approval-card-pad-1").bounds();
        let last_row = window.find(ElementId::Name(
            format!("approval-diff-pad-1-line-{last_row_ix}").into(),
        ));
        let prev_row = window.find(ElementId::Name(
            format!("approval-diff-pad-1-line-{}", last_row_ix - 1).into(),
        ));
        let combined = format!(
            "{}{}",
            prev_row.label().expect("prev label"),
            last_row.label().expect("last label")
        );
        assert!(last_row.label().expect("last").contains("\\ "));
        assert!(combined.contains("rm_r") && combined.contains("f_all();"));
        assert!(last_row.bounds().right() <= card_bounds.right());
        assert!(last_row.bounds().size.height <= px(TYPE_CODE_LINE + 1.0));
    });
}

struct NarrowCardHost {
    card: Entity<ApprovalCard>,
}

impl Render for NarrowCardHost {
    fn render(
        &mut self,
        _: &mut Window,
        _: &mut gpui_kit::Context<Self>,
    ) -> impl gpui_kit::IntoElement {
        div()
            .w(px(AGENT_PANEL_MIN_WIDTH))
            .h_full()
            .p(px(SPACE_3))
            .child(self.card.clone())
    }
}

fn open_narrow_card(
    cx: &mut TestAppContext,
    request: ApprovalRequest,
) -> (Entity<ApprovalCard>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        ui::init_theme(cx).expect("embedded theme loads");
        cx.set_reduce_motion(true);
    });
    let mut card_slot: Option<Entity<ApprovalCard>> = None;
    let (_, visual_cx) = cx.add_window_view(|window, cx| {
        let card = cx.new(|cx| ApprovalCard::new(request, cx));
        card_slot = Some(card.clone());
        let host = cx.new(|_| NarrowCardHost { card });
        Root::new(host, window, cx)
    });
    visual_cx.simulate_resize(size(px(960.0), px(800.0)));
    settle(visual_cx);
    (card_slot.expect("card created"), visual_cx)
}

#[gpui_kit::test]
fn set_request_moves_focus_off_allow_and_session_buttons(cx: &mut TestAppContext) {
    let (shell, cx) = open_window(cx);
    let (events, _sub) = subscribe_events(&shell, cx);
    set_entries(
        &shell,
        vec![AgentEntry::Approval(base_request("req-a", RiskClass::Edit))],
        cx,
    );

    // Focus Allow, then swap to a new external request.
    cx.update(|window, cx| {
        let AgentEntryView::Approval(card) = &shell.read(cx).agent_entries()[0] else {
            panic!("expected approval card");
        };
        card.read(cx).allow_focus().clone().focus(window, cx);
    });
    settle(cx);

    cx.update(|_, cx| {
        let card = match &shell.read(cx).agent_entries()[0] {
            AgentEntryView::Approval(card) => card.clone(),
            AgentEntryView::ToolCall(_) => panic!("expected approval card"),
        };
        card.update(cx, |this, cx| {
            this.set_request(base_request("req-b", RiskClass::External), cx);
        });
    });
    // Immediate Enter before settle AND Enter after settle must both do nothing.
    press_key(cx, "enter");
    assert!(events.borrow().is_empty());

    cx.update(|window, cx| {
        let AgentEntryView::Approval(card) = &shell.read(cx).agent_entries()[0] else {
            panic!("expected approval card");
        };
        assert!(!card.read(cx).allow_focus().is_focused(window));
        assert!(card.read(cx).card_focus().is_focused(window));
    });

    verify_session_focus_reset_on_set_request(&shell, &events, cx);
}

fn verify_session_focus_reset_on_set_request(
    shell: &Entity<MainWindow>,
    events: &Rc<RefCell<Vec<AgentPanelEvent>>>,
    cx: &mut VisualTestContext,
) {
    cx.update(|_, cx| {
        let card = match &shell.read(cx).agent_entries()[0] {
            AgentEntryView::Approval(card) => card.clone(),
            AgentEntryView::ToolCall(_) => panic!("expected approval card"),
        };
        card.update(cx, |this, cx| {
            this.set_request(base_request("req-c", RiskClass::Edit), cx);
        });
    });
    settle(cx);

    cx.update(|window, cx| {
        let AgentEntryView::Approval(card) = &shell.read(cx).agent_entries()[0] else {
            panic!("expected approval card");
        };
        card.read(cx).session_focus().clone().focus(window, cx);
    });
    settle(cx);

    cx.update(|_, cx| {
        let card = match &shell.read(cx).agent_entries()[0] {
            AgentEntryView::Approval(card) => card.clone(),
            AgentEntryView::ToolCall(_) => panic!("expected approval card"),
        };
        card.update(cx, |this, cx| {
            this.set_request(base_request("req-d", RiskClass::Edit), cx);
        });
    });
    press_key(cx, "enter");
    assert!(events.borrow().is_empty());

    cx.update(|window, cx| {
        let AgentEntryView::Approval(card) = &shell.read(cx).agent_entries()[0] else {
            panic!("expected approval card");
        };
        assert!(!card.read(cx).session_focus().is_focused(window));
        assert!(card.read(cx).card_focus().is_focused(window));
    });
}

#[gpui_kit::test]
fn edit_without_file_changes_can_be_allowed_and_external_file_change_without_diff_cannot(
    cx: &mut TestAppContext,
) {
    let (shell, cx) = open_window(cx);
    let (events, _sub) = subscribe_events(&shell, cx);

    let mut edit_run = base_request("run-edit", RiskClass::Edit);
    edit_run.action = "Run Hohmann.script".to_owned();
    edit_run.changes_files = false;
    edit_run.files.clear();
    edit_run.diff = DiffContent::None;

    let mut ext_file_nodiff = base_request("nodiff-ext", RiskClass::External);
    ext_file_nodiff.changes_files = true;
    ext_file_nodiff.diff = DiffContent::None;

    set_entries(
        &shell,
        vec![
            AgentEntry::Approval(edit_run),
            AgentEntry::Approval(ext_file_nodiff),
        ],
        cx,
    );

    let (edit_allow, ext_allow) = cx.update(|window, _| {
        let no_diff = window.find("approval-no-diff-run-edit");
        assert_eq!(no_diff.label(), Some("No file changes."));
        assert!(window.try_find("approval-session-run-edit").is_some());
        assert!(window.try_find("approval-no-diff-nodiff-ext").is_none());
        assert!(window.try_find("approval-session-nodiff-ext").is_none());
        (
            window.find("approval-allow-run-edit").bounds().center(),
            window.find("approval-allow-nodiff-ext").bounds().center(),
        )
    });

    cx.simulate_click(ext_allow, Modifiers::default());
    settle(cx);
    assert!(events.borrow().is_empty());

    cx.simulate_click(edit_allow, Modifiers::default());
    settle(cx);
    assert_eq!(
        *events.borrow(),
        vec![AgentPanelEvent::ApprovalAction {
            id: "run-edit".to_owned(),
            decision: ApprovalDecision::Allow,
        }]
    );
}

#[gpui_kit::test]
fn empty_action_files_path_or_arg_name_disables_allow(cx: &mut TestAppContext) {
    let (shell, cx) = open_window(cx);
    let (events, _sub) = subscribe_events(&shell, cx);

    let mut empty_action = base_request("empty-act", RiskClass::Edit);
    empty_action.action = "  ".to_owned();

    let mut no_files = base_request("empty-files", RiskClass::Edit);
    no_files.files.clear();

    let mut empty_path = base_request("empty-path", RiskClass::Edit);
    empty_path.files = vec!["".to_owned()];

    let mut empty_arg = base_request("empty-arg", RiskClass::Edit);
    empty_arg.arguments = vec![("   ".to_owned(), "val".to_owned())];

    for req in [empty_action, no_files, empty_path, empty_arg] {
        let id = req.id.clone();
        set_entries(&shell, vec![AgentEntry::Approval(req)], cx);
        let (allow_pt, session_pt) = cx.update(|window, _| {
            let allow_id = ElementId::Name(format!("approval-allow-{id}").into());
            let session_id = ElementId::Name(format!("approval-session-{id}").into());
            (
                window.find(allow_id).bounds().center(),
                window.find(session_id).bounds().center(),
            )
        });
        cx.simulate_click(allow_pt, Modifiers::default());
        cx.simulate_click(session_pt, Modifiers::default());
        settle(cx);
        assert!(events.borrow().is_empty(), "{id} must disable allow");
    }
}

#[gpui_kit::test]
fn final_newline_change_and_invisible_format_chars_show_in_approval_card(cx: &mut TestAppContext) {
    let (shell, cx) = open_window(cx);
    let mut req = base_request("nl-fmt", RiskClass::Edit);
    req.action = "Check\u{00AD}\u{034F}\u{3164}\u{E0041}".to_owned();
    req.diff = DiffContent::Text {
        before: "a\nb".to_owned(),
        after: "a\nb\n".to_owned(),
    };
    set_entries(&shell, vec![AgentEntry::Approval(req)], cx);

    cx.update(|window, _| {
        let card = window.find("approval-card-nl-fmt");
        let card_label = card.label().expect("card label");
        assert!(card_label.contains("\\u{00AD}"));
        assert!(card_label.contains("\\u{034F}"));
        assert!(card_label.contains("\\u{3164}"));
        assert!(card_label.contains("\\u{E0041}"));

        let diff_box = window.find("approval-diff-nl-fmt");
        let diff_label = diff_box.label().expect("diff label");
        assert!(diff_label.contains("+1 / -0"), "label was: {diff_label}");

        let nl_row = window.find("approval-diff-nl-fmt-line-2");
        let nl_label = nl_row.label().expect("newline row label");
        assert!(nl_label.contains("final newline"), "row was: {nl_label}");
    });
}

#[gpui_kit::test]
fn long_unbroken_action_path_and_arguments_wrap_within_card_width(cx: &mut TestAppContext) {
    let mut req = base_request("wrap-1", RiskClass::Edit);
    req.action = "A".repeat(180);
    req.files = vec!["P".repeat(180)];
    req.arguments = vec![("K".repeat(180), "V".repeat(180))];
    let (_, cx) = open_narrow_card(cx, req);

    cx.update(|window, _| {
        let card = window.find("approval-card-wrap-1").bounds();
        for id in [
            "approval-action-wrap-1",
            "approval-file-wrap-1-0",
            "approval-arg-key-wrap-1-0",
            "approval-arg-val-wrap-1-0",
        ] {
            let bounds = window.find(id).bounds();
            assert!(
                bounds.right() <= card.right(),
                "{id} overflowed card width: {:?} > {:?}",
                bounds.right(),
                card.right()
            );
            assert!(
                bounds.size.height >= px(64.0),
                "{id} did not wrap onto full multi-line height at 320 px: {:?}",
                bounds.size.height
            );
        }
    });
}
