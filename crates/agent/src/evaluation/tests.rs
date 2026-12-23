use super::*;

fn task_with(change: impl FnOnce(&mut TaskDefinition)) -> TaskDefinition {
    let mut task = TaskDefinition {
        name: "tutorial".to_string(),
        goal: "Run the tutorial.".to_string(),
        starting_files: Vec::new(),
        permission_mode: PermissionMode::Ask,
        max_turns: 10,
        max_tokens: 1_000,
        max_wall_seconds: DEFAULT_WALL_SECONDS,
        checks: Vec::new(),
    };
    change(&mut task);
    task
}

fn is_invalid(result: Result<(), EvaluationError>) -> bool {
    matches!(result, Err(EvaluationError::InvalidTask { .. }))
}

#[test]
fn auto_mode_is_refused_and_ask_or_read_only_are_allowed() {
    let auto = task_with(|task| task.permission_mode = PermissionMode::Auto);
    assert!(is_invalid(auto.validate()));
    let ask = task_with(|task| task.permission_mode = PermissionMode::Ask);
    assert!(ask.validate().is_ok());
    let read_only = task_with(|task| task.permission_mode = PermissionMode::ReadOnly);
    assert!(read_only.validate().is_ok());
}

#[test]
fn limits_have_upper_bounds_and_must_be_positive() {
    assert!(is_invalid(
        task_with(|task| task.max_turns = MAX_TURNS + 1).validate()
    ));
    assert!(is_invalid(task_with(|task| task.max_turns = 0).validate()));
    assert!(is_invalid(
        task_with(|task| task.max_tokens = MAX_TOKENS + 1).validate()
    ));
    assert!(is_invalid(
        task_with(|task| task.max_wall_seconds = MAX_WALL_SECONDS + 1).validate()
    ));
    assert!(is_invalid(
        task_with(|task| task.max_wall_seconds = 0).validate()
    ));
    assert!(
        task_with(|task| task.max_wall_seconds = MAX_WALL_SECONDS)
            .validate()
            .is_ok()
    );
}

#[test]
fn wall_clock_limit_defaults_when_the_task_sets_none() {
    let text = r#"{
        "name": "tutorial",
        "goal": "Run the tutorial.",
        "starting_files": [],
        "permission_mode": "ask",
        "max_turns": 10,
        "max_tokens": 1000,
        "checks": []
    }"#;
    let task = TaskDefinition::from_json(text).expect("task parses");
    assert_eq!(task.max_wall_seconds, DEFAULT_WALL_SECONDS);
}

#[test]
fn unsafe_relative_paths_are_refused_in_any_part() {
    for path in [
        "./.gmat-rebuild/x",
        "a/./b",
        ".",
        ".GMAT-REBUILD/x",
        "sub/.Gmat-Rebuild/x",
        "sub/.gmat-rebuild",
        "../x",
        "a/../b",
        "/absolute.script",
        "a\\..\\b",
        "  ",
    ] {
        assert!(
            validate_relative_path(path).is_err(),
            "{path} must be refused"
        );
    }
}

#[test]
fn plain_relative_paths_are_accepted() {
    for path in ["mission.script", "notes/run.script", "a/b/c.txt"] {
        assert!(validate_relative_path(path).is_ok(), "{path} must pass");
    }
}
