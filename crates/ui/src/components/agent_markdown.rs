//! Formatted agent answers. The toolkit's text view draws the markdown.
//!
//! Safety rules for this file:
//! - Agent text is escaped first, so control and direction characters show as escapes.
//! - Every image, in markdown or in inline HTML, goes through `no_image`. That resolver
//!   never names a file or a web address, so the toolkit cannot start a load.
//! - A link click opens nothing here. Only a checked `http` or `https` address reaches
//!   the callback, and the panel asks the user before it opens the address.

use std::sync::Arc;

use gpui_kit::{
    App, ClickEvent, ElementId, ImageSource, PromptLevel, SharedString, SharedUri, Window,
    component::text::TextView,
};

use crate::components::safe_text::{escape_layout_text, is_control_or_direction_char};

/// Called with a checked address when a link in agent text is clicked.
pub type LinkCallback = Arc<dyn Fn(String, &mut Window, &mut App) + Send + Sync>;

/// Inputs for one formatted agent answer.
pub struct AgentMarkdownProps {
    /// Stable id of the text view.
    pub id: ElementId,
    /// Raw agent text. It is escaped before it is drawn.
    pub text: String,
    /// Receives the address of a clicked `http` or `https` link.
    pub on_link: LinkCallback,
}

/// Returns the text the view draws: escaped, with line breaks kept.
pub fn prepared_source(text: &str) -> String {
    escape_layout_text(text).text
}

/// Checks a link address and returns it without surrounding spaces.
/// Only `http://` and `https://` addresses pass. An address with a control
/// or direction character, or with a space inside it, is refused.
pub fn safe_link(address: &str) -> Option<String> {
    let trimmed = address.trim();
    if trimmed.chars().any(is_control_or_direction_char) {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    let rest = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))?;
    if rest.is_empty() || rest.chars().any(char::is_whitespace) {
        return None;
    }
    Some(trimmed.to_owned())
}

/// The image resolver. It never names a file or a web address, so the toolkit
/// cannot start a load. The source it returns has no image, so the view draws
/// nothing in place of the image (or its alternative text).
pub fn no_image(_uri: &SharedUri) -> ImageSource {
    ImageSource::from(|_: &mut Window, _: &mut App| None)
}

/// Draws an agent answer as formatted text.
pub fn agent_markdown(props: AgentMarkdownProps) -> TextView {
    let on_link = props.on_link;
    TextView::markdown(props.id, prepared_source(&props.text))
        .image_source(no_image)
        .on_link_click(
            move |url: &SharedString, _event: &ClickEvent, window: &mut Window, cx: &mut App| {
                if let Some(address) = safe_link(url) {
                    on_link(address, window, cx);
                }
            },
        )
}

/// The answers on the link prompt. "Open" is first, so it is answer 0.
pub const LINK_ANSWERS: [&str; 2] = ["Open", "Cancel"];

/// Whether a prompt answer opens the link. Only "Open" does. "Cancel", or closing the prompt,
/// opens nothing.
pub fn answer_opens_link(answer: usize) -> bool {
    LINK_ANSWERS.get(answer).copied() == Some("Open")
}

/// Asks the user before a link opens. The checked address is shown in the prompt, and the
/// address opens only if the user answers "Open".
pub fn confirm_and_open(address: String, window: &mut Window, cx: &mut App) {
    let reply = window.prompt(
        PromptLevel::Info,
        "Open this link?",
        Some(address.as_str()),
        &LINK_ANSWERS,
        cx,
    );
    cx.spawn(async move |cx| {
        if let Ok(answer) = reply.await
            && answer_opens_link(answer)
        {
            cx.update(|cx| cx.open_url(&address));
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_open_answer_opens_the_link() {
        assert!(answer_opens_link(0));
        assert!(!answer_opens_link(1));
        assert!(!answer_opens_link(2));
    }

    #[test]
    fn safe_link_accepts_http_and_https() {
        assert_eq!(
            safe_link("https://example.com/a?b=1"),
            Some("https://example.com/a?b=1".to_owned())
        );
        assert_eq!(
            safe_link("http://example.com"),
            Some("http://example.com".to_owned())
        );
    }

    #[test]
    fn safe_link_accepts_upper_case_scheme() {
        assert_eq!(
            safe_link("HTTPS://Example.com"),
            Some("HTTPS://Example.com".to_owned())
        );
    }

    #[test]
    fn safe_link_removes_leading_and_trailing_spaces() {
        assert_eq!(
            safe_link("  https://example.com  "),
            Some("https://example.com".to_owned())
        );
    }

    #[test]
    fn safe_link_refuses_other_schemes_and_no_scheme() {
        for address in [
            "javascript:alert(1)",
            "file:///etc/passwd",
            "data:text/html,hi",
            "mailto:someone@example.com",
            "myapp://open",
            "example.com",
            "",
        ] {
            assert_eq!(safe_link(address), None, "address {address:?}");
        }
    }

    #[test]
    fn safe_link_refuses_empty_host_and_inner_spaces() {
        assert_eq!(safe_link("https://"), None);
        assert_eq!(safe_link("https://exa mple.com"), None);
    }

    #[test]
    fn safe_link_refuses_direction_and_control_characters() {
        assert_eq!(safe_link("https://exa\u{202E}mple.com"), None);
        assert_eq!(safe_link("https://example.com\n.evil"), None);
    }

    #[test]
    fn prepared_source_escapes_direction_characters() {
        let source = prepared_source("safe\u{202E}txt\u{2066}");
        assert!(!source.contains('\u{202E}'));
        assert!(!source.contains('\u{2066}'));
        assert_eq!(source, "safe\\u{202E}txt\\u{2066}");
    }

    #[test]
    fn prepared_source_keeps_line_breaks() {
        assert_eq!(prepared_source("a\r\nb\nc"), "a\nb\nc");
    }

    #[test]
    fn image_resolver_never_returns_a_file_or_web_source() {
        for address in [
            "https://example.com/a.png",
            "http://example.com/a.png",
            "file:///etc/passwd",
            "data:image/png;base64,AAAA",
            "a.png",
        ] {
            let source = no_image(&SharedUri::from(address));
            assert!(
                matches!(source, ImageSource::Custom(_)),
                "address {address:?} must not give a resource source"
            );
        }
    }
}
