//! The plain words an approval card shows for a request: its risk caption, its title and one
//! line about what it does. The raw action name stays on the card beside them.

use crate::{
    components::agent_model::{ApprovalRequest, RiskClass},
    icons::Glyph,
};

/// The icon and words of the caption above the title.
pub(crate) fn caption(request: &ApprovalRequest) -> (Glyph, &'static str) {
    match request.risk {
        RiskClass::External => (Glyph::Warn, "External: reaches outside the workspace"),
        RiskClass::Forbidden => (Glyph::Slash, "Forbidden: cannot be allowed"),
        RiskClass::Read => (Glyph::Eye, "Read: changes nothing"),
        RiskClass::Edit if request.action == "run.start" => {
            (Glyph::Play, "Edit: a run with no external effect")
        }
        RiskClass::Edit if request.changes_files => {
            (Glyph::Pencil, "Edit: reversible, inside the workspace")
        }
        RiskClass::Edit => (Glyph::Pencil, "Edit: changes no file"),
    }
}

/// A title in plain words, or `None` when the action has none and is its own title. `file` is
/// the first file of the request, already escaped.
pub(crate) fn title(action: &str, file: Option<&str>) -> Option<String> {
    let on_file = |verb: &str| Some(format!("{verb} {}", file?));
    match action {
        "run.start" => on_file("Run"),
        "script.edit" => on_file("Edit"),
        "mission.new" => on_file("Create"),
        "edit.undo" => on_file("Undo the last edit to"),
        "run.stop" => Some("Stop a run".to_owned()),
        "run.pause" => Some("Pause a run".to_owned()),
        "run.resume" => Some("Resume a run".to_owned()),
        _ => None,
    }
}

/// One line about what allowing the request does.
pub(crate) fn summary(request: &ApprovalRequest) -> &'static str {
    let external = request.risk == RiskClass::External;
    match request.action.as_str() {
        "run.start" if external => {
            "Starts a GMAT run of this mission. An external action asks every time."
        }
        "run.start" => "Starts a GMAT run of this mission.",
        _ if request.changes_files && external => {
            "Changes the files listed below. An external action asks every time."
        }
        _ if request.changes_files => "Changes the files listed below.",
        _ => request.risk.description(),
    }
}

#[cfg(test)]
mod tests {
    use super::title;

    #[test]
    fn a_known_action_gets_a_title_in_words() {
        assert_eq!(
            title("run.start", Some("a.script")).as_deref(),
            Some("Run a.script")
        );
        assert_eq!(title("run.stop", None).as_deref(), Some("Stop a run"));
    }

    #[test]
    fn an_unknown_action_or_a_missing_file_keeps_the_action_as_title() {
        assert_eq!(title("Write the mission file", Some("a.script")), None);
        assert_eq!(title("script.edit", None), None);
    }
}
