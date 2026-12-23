//! A plain sentence for a missing or unloadable Python. GMAT's own message stays in the text;
//! the sentence follows it and says what to install and how to rebuild the engine.

/// The sentence added after GMAT's message when a Python call or plugin fails.
pub const PYTHON_HINT: &str = "Python is missing or cannot be loaded. GMAT's Python functions \
work with Python 3.9 to 3.14, and the engine must be built with that Python: install one of \
those versions, then run scripts/build-engine.";

/// True when a GMAT message is about Python: a Python function the engine cannot create, or a
/// Python plugin that fails to load.
pub fn is_python_message(text: &str) -> bool {
    text.contains("CallPythonFunction")
        || text.contains("libPythonInterface")
        || text.contains("Pythoninterface cannot be accessed")
        || text.contains("could not load the Python interface")
}

/// The text with `PYTHON_HINT` after it when the text is about Python. Other text is returned
/// unchanged, and text that already has the sentence is not given it twice.
pub fn with_python_hint(text: &str) -> String {
    if is_python_message(text) && !text.contains(PYTHON_HINT) {
        format!("{text} {PYTHON_HINT}")
    } else {
        text.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::{PYTHON_HINT, is_python_message, with_python_hint};

    #[test]
    fn gmat_python_function_message_gets_the_sentence_after_it() {
        let gmat = r#"Cannot create a Command type "CallPythonFunction""#;
        let text = with_python_hint(gmat);
        assert!(text.starts_with(gmat), "GMAT's message is kept: {text}");
        assert!(text.ends_with(PYTHON_HINT));
        assert!(text.contains("Python 3.9 to 3.14"));
        assert!(text.contains("scripts/build-engine"));
    }

    #[test]
    fn failed_python_plugin_messages_get_the_sentence() {
        for gmat in [
            r#"*** Error loading "libPythonInterface_py313": GMAT could not load the Python interface."#,
            "The Pythoninterface cannot be accessed",
        ] {
            assert!(is_python_message(gmat), "{gmat}");
            assert!(with_python_hint(gmat).ends_with(PYTHON_HINT));
        }
    }

    #[test]
    fn other_messages_and_repeats_are_unchanged() {
        let other = "Spacecraft Sat is not defined";
        assert_eq!(with_python_hint(other), other);
        let once = with_python_hint("CallPythonFunction");
        assert_eq!(with_python_hint(&once), once);
    }
}
