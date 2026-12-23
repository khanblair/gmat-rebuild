//! Reads the signature of a GMAT function from its script file, and writes the line that calls it.
//!
//! The signature comes from the first `function` line, such as `function [out1, out2] = Name(in1)`.
//! The file is a user file inside the workspace, so it is read with the same checks as other
//! workspace reads: a relative path with normal parts only, no links, a regular file, and at most
//! [`MAX_FUNCTION_FILE_BYTES`] bytes read.

use std::fs;
use std::path::{Path, PathBuf};

use thiserror::Error;

use crate::safe_file::{SafeFileError, open_regular, read_chunk, relative_parts};

/// The most bytes of a function file that are read. The `function` line is near the top.
pub const MAX_FUNCTION_FILE_BYTES: usize = 64 * 1024;

/// The inputs and outputs named on a function's `function` line, in order.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FunctionSignature {
    pub outputs: Vec<String>,
    pub inputs: Vec<String>,
}

/// Why a function signature could not be read. The caller shows the message and leaves the
/// fields empty.
#[derive(Debug, Error)]
pub enum SignatureError {
    #[error("The function file is outside the workspace.")]
    Outside,
    #[error("{0}")]
    File(#[from] SafeFileError),
    #[error("The function file has no function line.")]
    NoFunctionLine,
    #[error("The function line is not in the form function [out] = Name(in).")]
    Malformed,
}

/// Reads the signature of the function file at `function_path`. A relative path is taken from
/// `mission_dir`, which must be inside `workspace`.
pub fn read_signature(
    workspace: &Path,
    mission_dir: &Path,
    function_path: &str,
) -> Result<FunctionSignature, SignatureError> {
    let base = inside_workspace(workspace, mission_dir)?;
    let relative = relative_parts(function_path)?;
    let (mut file, _size) = open_regular(&base, &relative, function_path)?;
    let bytes = read_chunk(&mut file, function_path, 0, MAX_FUNCTION_FILE_BYTES)?;
    parse_signature(&String::from_utf8_lossy(&bytes))
}

/// The real path of `folder`, if it is the workspace or inside it. Any failure counts as outside,
/// because the check cannot be made.
fn inside_workspace(workspace: &Path, folder: &Path) -> Result<PathBuf, SignatureError> {
    let root = fs::canonicalize(workspace).map_err(|_| SignatureError::Outside)?;
    let real = fs::canonicalize(folder).map_err(|_| SignatureError::Outside)?;
    if real.starts_with(&root) {
        Ok(real)
    } else {
        Err(SignatureError::Outside)
    }
}

/// Reads the signature from the text of a function file. Only the first `function` line counts.
pub fn parse_signature(text: &str) -> Result<FunctionSignature, SignatureError> {
    let line = text
        .lines()
        .find_map(function_line)
        .ok_or(SignatureError::NoFunctionLine)?;
    split_line(line).ok_or(SignatureError::Malformed)
}

/// The text after `function` on a line, with any `%` comment removed. None for other lines.
fn function_line(raw: &str) -> Option<&str> {
    let code = raw.split('%').next().unwrap_or("").trim();
    let rest = code.strip_prefix("function")?;
    let is_keyword =
        rest.is_empty() || rest.starts_with(char::is_whitespace) || rest.starts_with('[');
    is_keyword.then(|| rest.trim())
}

/// Splits the text after `function` into outputs and the `Name(inputs)` part.
fn split_line(rest: &str) -> Option<FunctionSignature> {
    let (outputs, call) = match rest.strip_prefix('[') {
        Some(after) => {
            let (inside, tail) = after.split_once(']')?;
            let call = tail.trim_start().strip_prefix('=')?;
            (names(inside)?, call)
        }
        None => match rest.find(['=', '(']) {
            Some(index) if rest.as_bytes()[index] == b'=' => {
                (vec![identifier(&rest[..index])?], &rest[index + 1..])
            }
            _ => (Vec::new(), rest),
        },
    };
    let (name, args) = call.trim().split_once('(')?;
    identifier(name)?;
    let inputs = names(args.strip_suffix(')')?)?;
    Some(FunctionSignature { outputs, inputs })
}

/// A comma-separated list of names. A blank list is empty.
fn names(list: &str) -> Option<Vec<String>> {
    if list.trim().is_empty() {
        return Some(Vec::new());
    }
    list.split(',').map(identifier).collect()
}

/// A name that starts with a letter or `_`, then letters, digits or `_`.
fn identifier(text: &str) -> Option<String> {
    let name = text.trim();
    let mut chars = name.chars();
    let first_ok = chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_');
    let rest_ok = chars.all(|c| c.is_ascii_alphanumeric() || c == '_');
    (first_ok && rest_ok).then(|| name.to_owned())
}

/// The line that calls a function from a mission sequence. A call with no outputs uses an empty
/// bracket, `[] = Name();`, so the line reads back as an assignment-style call.
pub fn call_line(name: &str, signature: &FunctionSignature) -> String {
    let inputs = signature.inputs.join(", ");
    let outputs = signature.outputs.join(", ");
    format!("[{outputs}] = {name}({inputs});")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outputs_and_inputs(text: &str) -> (Vec<String>, Vec<String>) {
        let sig = parse_signature(text).expect("signature parses");
        (sig.outputs, sig.inputs)
    }

    #[test]
    fn a_function_with_no_outputs_has_only_inputs() {
        let (outs, ins) = outputs_and_inputs("function Show(x, y)\n");
        assert!(outs.is_empty());
        assert_eq!(ins, ["x", "y"]);
    }

    #[test]
    fn one_output_is_read_with_or_without_brackets() {
        let (outs, ins) = outputs_and_inputs("function out = Scale(in)\n");
        assert_eq!(outs, ["out"]);
        assert_eq!(ins, ["in"]);
        let (outs, _) = outputs_and_inputs("function [out] = Scale(in)\n");
        assert_eq!(outs, ["out"]);
    }

    #[test]
    fn several_outputs_and_no_inputs_are_read() {
        let (outs, ins) = outputs_and_inputs("function [a, b_2] = Pair()\n");
        assert_eq!(outs, ["a", "b_2"]);
        assert!(ins.is_empty());
    }

    #[test]
    fn comments_and_lines_before_the_function_line_are_skipped() {
        let text = "% header function Fake(q)\n\n  %function Other(z)\n  function [r] = Calc(u) % note\nfunction Second(v)\n";
        let (outs, ins) = outputs_and_inputs(text);
        assert_eq!(outs, ["r"]);
        assert_eq!(ins, ["u"]);
    }

    #[test]
    fn a_file_with_no_function_line_is_refused() {
        let err = parse_signature("% only a comment\nGlobal x;\n").unwrap_err();
        assert!(matches!(err, SignatureError::NoFunctionLine));
    }

    #[test]
    fn a_broken_function_line_is_refused() {
        let bad_lines = [
            "function [a Name(x)",
            "function Name(x",
            "function 1bad = Name()",
            "function",
        ];
        for bad in bad_lines {
            let err = parse_signature(bad).unwrap_err();
            assert!(matches!(err, SignatureError::Malformed), "{bad}");
        }
    }

    #[test]
    fn a_word_that_only_starts_with_function_is_not_the_keyword() {
        let err = parse_signature("functional = Name(x)\n").unwrap_err();
        assert!(matches!(err, SignatureError::NoFunctionLine));
    }

    #[test]
    fn call_line_uses_outputs_inputs_and_an_empty_bracket_for_none() {
        let sig = FunctionSignature {
            outputs: vec!["a".into(), "b".into()],
            inputs: vec!["x".into(), "y".into()],
        };
        assert_eq!(call_line("Helper", &sig), "[a, b] = Helper(x, y);");
        assert_eq!(
            call_line("Helper", &FunctionSignature::default()),
            "[] = Helper();"
        );
    }

    fn scratch(tag: &str) -> std::path::PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("sig-{tag}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&dir).expect("scratch folder");
        dir
    }

    #[test]
    fn a_function_file_inside_the_workspace_is_read() {
        let root = scratch("inside");
        let mission = root.join("missions");
        fs::create_dir_all(&mission).expect("mission folder");
        fs::write(mission.join("calc.gmf"), "function [r] = Calc(u)\n").expect("write");
        let sig = read_signature(&root, &mission, "calc.gmf").expect("reads");
        assert_eq!(sig.outputs, ["r"]);
        assert_eq!(sig.inputs, ["u"]);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_mission_folder_outside_the_workspace_is_refused() {
        let base = scratch("outside");
        let workspace = base.join("ws");
        let elsewhere = base.join("other");
        fs::create_dir_all(&workspace).expect("workspace");
        fs::create_dir_all(&elsewhere).expect("other folder");
        fs::write(elsewhere.join("calc.gmf"), "function r = Calc(u)\n").expect("write");
        let err = read_signature(&workspace, &elsewhere, "calc.gmf").unwrap_err();
        assert!(matches!(err, SignatureError::Outside));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn a_path_that_leaves_the_mission_folder_is_refused() {
        let root = scratch("escape");
        fs::create_dir_all(&root).expect("root");
        let err = read_signature(&root, &root, "../calc.gmf").unwrap_err();
        assert!(matches!(err, SignatureError::File(_)));
        let _ = fs::remove_dir_all(&root);
    }
}
