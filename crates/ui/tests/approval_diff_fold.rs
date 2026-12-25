//! Window tests of the edit card's diff: the changed lines are on screen when the card shows,
//! every changed row stays when unchanged lines are folded, and the whole file stays one button
//! away.

mod common;

use common::*;
use gpui_kit::{Entity, TestAppContext, VisualTestContext, px, size, test::TestWindowExt as _};
use ui::components::{
    APPROVAL_DIFF_ROWS, ApprovalCard, ApprovalRequest, ApprovalState, DiffContent, DiffLineKind,
    DiffView, RiskClass, ShownRow,
};

/// An edit of a file of 500 lines that changes each line in `changed`. `width` pads every line,
/// so each one wraps into several rows.
fn edit_request(changed: &[usize], width: usize) -> ApprovalRequest {
    let line = |n: usize| format!("{:<width$}line {n}\n", "%");
    let before: String = (1..=500).map(line).collect();
    let after: String = (1..=500)
        .map(|n| match changed.contains(&n) {
            true => format!("changed {n}\n"),
            false => line(n),
        })
        .collect();
    ApprovalRequest {
        id: "req-1".to_owned(),
        action: "script.edit".to_owned(),
        changes_files: true,
        files: vec!["Alpha.script".to_owned()],
        arguments: Vec::new(),
        diff: DiffContent::Text { before, after },
        risk: RiskClass::Edit,
        state: ApprovalState::Pending,
        incomplete_reason: None,
    }
}

type Card<'a> = (
    Entity<ApprovalCard>,
    Entity<DiffView>,
    &'a mut VisualTestContext,
);

fn open_card(cx: &mut TestAppContext, request: ApprovalRequest) -> Card<'_> {
    let (card, cx) = open_in_root(cx, |_, cx| ApprovalCard::new(request, cx));
    cx.simulate_resize(size(px(400.0), px(900.0)));
    settle(cx);
    let diff = cx.update(|_, app| card.read(app).diff_view().expect("diff").clone());
    (card, diff, cx)
}

/// The index, in the full diff, of each changed row in the list, and its place in the list.
fn changed_rows(diff: &Entity<DiffView>, cx: &mut VisualTestContext) -> Vec<(usize, usize)> {
    cx.update(|_, app| {
        let view = diff.read(app);
        (view.shown_rows().iter().enumerate())
            .filter_map(|(place, shown)| match shown {
                ShownRow::Row(ix) if view.rows()[*ix].kind != DiffLineKind::Unchanged => {
                    Some((place, *ix))
                }
                _ => None,
            })
            .collect()
    })
}

fn all_changed(diff: &Entity<DiffView>, cx: &mut VisualTestContext) -> usize {
    cx.update(|_, app| {
        let rows = diff.read(app).rows();
        (rows.iter())
            .filter(|row| row.kind != DiffLineKind::Unchanged)
            .count()
    })
}

fn on_screen(cx: &mut VisualTestContext, id: String) -> bool {
    cx.update(|window, _| window.try_find(id).is_some())
}

fn summary(cx: &mut VisualTestContext) -> String {
    cx.update(|window, _| {
        let found = window.find("approval-diff-req-1");
        found.label().expect("label").to_owned()
    })
}

fn shown_and_all(diff: &Entity<DiffView>, cx: &mut VisualTestContext) -> (usize, usize) {
    cx.update(|_, app| {
        let view = diff.read(app);
        (view.shown_rows().len(), view.rows().len())
    })
}

#[gpui_kit::test]
fn a_change_far_down_a_long_file_is_on_screen_with_its_context(cx: &mut TestAppContext) {
    let (_card, diff, cx) = open_card(cx, edit_request(&[400], 0));
    let changed = changed_rows(&diff, cx);
    assert_eq!(changed.len(), all_changed(&diff, cx));
    for (place, ix) in changed {
        assert!(place < APPROVAL_DIFF_ROWS, "row {ix} is at place {place}");
        assert!(on_screen(cx, format!("approval-diff-req-1-line-{ix}")));
    }
    assert_eq!(summary(cx), "Diff, +1 / -1 lines (501 total)");
}

#[gpui_kit::test]
fn long_context_lines_do_not_push_the_change_out_of_view(cx: &mut TestAppContext) {
    // Each context line wraps into five rows, so two of them fill most of the box.
    let (_card, diff, cx) = open_card(cx, edit_request(&[400], 110));
    let changed = changed_rows(&diff, cx);
    let (place, first) = changed[0];
    assert!(
        place >= APPROVAL_DIFF_ROWS / 2,
        "the change starts low in the list"
    );
    assert!(on_screen(cx, format!("approval-diff-req-1-line-{first}")));
}

#[gpui_kit::test]
fn two_changes_far_apart_are_both_on_screen_with_no_key_press(cx: &mut TestAppContext) {
    let (_card, diff, cx) = open_card(cx, edit_request(&[20, 480], 0));
    let changed = changed_rows(&diff, cx);
    assert_eq!(changed.len(), 4);
    assert_eq!(changed.len(), all_changed(&diff, cx));
    assert_eq!(summary(cx), "Diff, +2 / -2 lines in 2 places (502 total)");
    for (_, ix) in changed {
        assert!(on_screen(cx, format!("approval-diff-req-1-line-{ix}")));
    }
    assert!(!on_screen(cx, "approval-diff-req-1-more".to_owned()));
}

#[gpui_kit::test]
fn changes_that_do_not_fit_the_box_are_announced(cx: &mut TestAppContext) {
    let (_card, diff, cx) = open_card(cx, edit_request(&[20, 120, 240, 360, 480], 0));
    let changed = changed_rows(&diff, cx);
    assert_eq!(changed.len(), all_changed(&diff, cx));
    assert!(shown_and_all(&diff, cx).0 > APPROVAL_DIFF_ROWS);
    let note = cx.update(|window, _| {
        let found = window.find("approval-diff-req-1-more");
        found.label().expect("label").to_owned()
    });
    assert_eq!(note, "Scroll to see all 10 changed lines.");
    // The last change is one key away.
    let (_, last) = changed[changed.len() - 1];
    let focus = cx.update(|_, app| diff.read(app).focus_handle().clone());
    focus_on(cx, &focus);
    press(cx, "end");
    assert!(on_screen(cx, format!("approval-diff-req-1-line-{last}")));
}

/// A rewrite has nothing to fold, and its box still says that it holds more.
#[gpui_kit::test]
fn a_rewrite_longer_than_the_box_is_announced_too(cx: &mut TestAppContext) {
    let text = |word: &str| (0..30).map(|n| format!("{word} {n}\n")).collect::<String>();
    let mut request = edit_request(&[1], 0);
    request.diff = DiffContent::Text {
        before: text("old"),
        after: text("new"),
    };
    let (_card, diff, cx) = open_card(cx, request);
    let (shown, all) = shown_and_all(&diff, cx);
    assert_eq!(shown, all);
    assert!(on_screen(cx, "approval-diff-req-1-more".to_owned()));
}

#[gpui_kit::test]
fn show_whole_file_lists_every_row_and_folds_again(cx: &mut TestAppContext) {
    let (card, diff, cx) = open_card(cx, edit_request(&[400], 0));
    let (folded, all) = shown_and_all(&diff, cx);
    assert!(folded < APPROVAL_DIFF_ROWS && all > 500);

    let button = cx.update(|window, _| window.find("approval-diff-req-1-fold").bounds().center());
    cx.simulate_click(button, Default::default());
    settle(cx);
    assert_eq!(shown_and_all(&diff, cx), (all, all), "the whole file");
    let (_, first) = changed_rows(&diff, cx)[0];
    assert!(on_screen(cx, format!("approval-diff-req-1-line-{first}")));

    // The card redraws with the same request: the whole file stays open.
    cx.update(|_, app| {
        card.update(app, |card, cx| {
            let same = card.request().clone();
            card.set_request(same, cx);
        });
    });
    settle(cx);
    let kept = cx.update(|_, app| card.read(app).diff_view().cloned());
    assert_eq!(kept.as_ref(), Some(&diff));

    cx.simulate_click(button, Default::default());
    settle(cx);
    assert_eq!(shown_and_all(&diff, cx).0, folded);
}

#[gpui_kit::test]
fn show_whole_file_works_from_the_keyboard(cx: &mut TestAppContext) {
    let (_card, diff, cx) = open_card(cx, edit_request(&[400], 0));
    let (folded, all) = shown_and_all(&diff, cx);
    let focus = cx.update(|_, app| diff.read(app).focus_handle().clone());
    assert!(tab_reaches(cx, &focus), "Tab reaches the diff view");
    press(cx, "tab");
    press(cx, "enter");
    assert_eq!(shown_and_all(&diff, cx).0, all, "Enter on the button");
    press(cx, "space");
    assert_eq!(shown_and_all(&diff, cx).0, folded, "Space folds again");
}

#[gpui_kit::test]
fn a_diff_with_nothing_to_fold_has_no_button(cx: &mut TestAppContext) {
    let mut request = edit_request(&[1], 0);
    request.diff = DiffContent::Text {
        before: "a\nb\n".to_owned(),
        after: "a\nc\n".to_owned(),
    };
    let (_card, diff, cx) = open_card(cx, request);
    assert!(!on_screen(cx, "approval-diff-req-1-fold".to_owned()));
    let (shown, all) = shown_and_all(&diff, cx);
    assert_eq!(shown, all);
}
