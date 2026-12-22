//! Pure field-escaping and section rendering helpers for `ApprovalCard`.

use gpui_kit::{
    ElementId, Hsla, InteractiveElement, IntoElement, ParentElement, Styled, TestSupportExt as _,
    assets::IconName as LucideIcon,
    component::{Icon, Sizable as _, Theme, h_flex, v_flex},
    div, px,
};

use crate::{
    components::{agent_model::ApprovalRequest, safe_text::escape_visible_text},
    tokens::{ICON_SMALL, SPACE_1, SPACE_2, TYPE_LABEL_SIZE},
};

pub(crate) struct EscapedApprovalFields {
    pub action: String,
    pub files: Vec<String>,
    pub arguments: Vec<(String, String)>,
    pub unshowable_reason: Option<String>,
    pub had_escaped: bool,
}

pub(crate) fn escape_approval_fields(request: &ApprovalRequest) -> EscapedApprovalFields {
    let action = escape_visible_text(&request.action);
    let mut had_escaped = action.had_escaped;

    let mut files = Vec::with_capacity(request.files.len());
    for file in &request.files {
        let escaped = escape_visible_text(file);
        had_escaped |= escaped.had_escaped;
        files.push(escaped.text);
    }

    let mut arguments = Vec::with_capacity(request.arguments.len());
    for (k, v) in &request.arguments {
        let ek = escape_visible_text(k);
        let ev = escape_visible_text(v);
        had_escaped |= ek.had_escaped || ev.had_escaped;
        arguments.push((ek.text, ev.text));
    }

    let unshowable_reason = request.unshowable_reason().map(|reason| {
        let escaped = escape_visible_text(&reason);
        had_escaped |= escaped.had_escaped;
        escaped.text
    });

    EscapedApprovalFields {
        action: action.text,
        files,
        arguments,
        unshowable_reason,
        had_escaped,
    }
}

pub(crate) fn render_file_list(id: &str, files: &[String], theme: &Theme) -> impl IntoElement {
    let heading = if files.len() == 1 {
        "File".to_owned()
    } else {
        format!("Files ({})", files.len())
    };
    let mut section = v_flex().w_full().min_w_0().gap(px(SPACE_1)).child(
        div()
            .text_size(px(TYPE_LABEL_SIZE))
            .text_color(theme.muted_foreground)
            .child(heading),
    );
    if files.is_empty() {
        section = section.child(
            div()
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(theme.muted_foreground)
                .child("No files listed"),
        );
    } else {
        for (ix, path) in files.iter().enumerate() {
            section = section.child(
                div()
                    .id(ElementId::Name(format!("approval-file-{id}-{ix}").into()))
                    .test_support()
                    .w_full()
                    .min_w_0()
                    .whitespace_normal()
                    .font_family(theme.mono_font_family.clone())
                    .text_size(px(TYPE_LABEL_SIZE))
                    .text_color(theme.foreground)
                    .child(path.clone()),
            );
        }
    }
    section
}

pub(crate) fn render_arguments(
    id: &str,
    args: &[(String, String)],
    theme: &Theme,
) -> impl IntoElement {
    v_flex()
        .w_full()
        .min_w_0()
        .gap(px(SPACE_1))
        .child(
            div()
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(theme.muted_foreground)
                .child("Arguments"),
        )
        .children(args.iter().enumerate().map(|(ix, (key, value))| {
            v_flex()
                .w_full()
                .min_w_0()
                .font_family(theme.mono_font_family.clone())
                .text_size(px(TYPE_LABEL_SIZE))
                .child(
                    div()
                        .id(ElementId::Name(
                            format!("approval-arg-key-{id}-{ix}").into(),
                        ))
                        .test_support()
                        .w_full()
                        .min_w_0()
                        .whitespace_normal()
                        .text_color(theme.muted_foreground)
                        .child(format!("{key}:")),
                )
                .child(
                    div()
                        .id(ElementId::Name(
                            format!("approval-arg-val-{id}-{ix}").into(),
                        ))
                        .test_support()
                        .w_full()
                        .min_w_0()
                        .whitespace_normal()
                        .pl(px(SPACE_2))
                        .text_color(theme.foreground)
                        .child(value.clone()),
                )
        }))
}

pub(crate) fn render_notice(icon: LucideIcon, text: &str, color: Hsla) -> impl IntoElement {
    h_flex()
        .w_full()
        .items_start()
        .gap(px(SPACE_2))
        .child(Icon::new(icon).with_size(px(ICON_SMALL)).text_color(color))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .whitespace_normal()
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(color)
                .child(text.to_owned()),
        )
}
