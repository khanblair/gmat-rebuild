//! What the agent panel says about the open mission: its name, and questions to start with.
//! A question is offered only when it is true for the mission.

use gpui_kit::{App, Context};
use ui::components::{MissionCommand, OutputTreeState, RunOutcome, sorted_runs_newest_first};

use crate::shell::MainWindow;

/// The GMAT type of the solver whose iteration limit a suggestion lowers.
const CORRECTOR_TYPE: &str = "DifferentialCorrector";

/// What the suggestions depend on.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct MissionFacts {
    /// Whether the mission has any command.
    pub has_commands: bool,
    /// Goals the mission's solvers must meet.
    pub goals: usize,
    pub has_target: bool,
    pub has_optimize: bool,
    /// The name of a differential corrector, when the mission has one.
    pub corrector: Option<String>,
    /// Whether the newest run of this mission ended without converging.
    pub last_run_not_converged: bool,
}

impl MissionFacts {
    /// Adds what these commands and their children say about the mission.
    fn read_commands(&mut self, commands: &[MissionCommand]) {
        for command in commands {
            self.has_commands = true;
            match command.type_name.as_str() {
                "Achieve" => self.goals += 1,
                "Target" => self.has_target = true,
                "Optimize" => self.has_optimize = true,
                _ => {}
            }
            self.read_commands(&command.children);
        }
    }
}

/// The questions to offer for a mission, the most pressing first.
pub(crate) fn suggestions(facts: &MissionFacts) -> Vec<String> {
    let mut out = Vec::new();
    if !facts.has_commands {
        return out;
    }
    if facts.last_run_not_converged {
        out.push("Why didn't the last run converge?".to_owned());
    }
    out.push(match facts.goals {
        0 => "Run the mission and summarize the result".to_owned(),
        1 => "Run the mission and check that the goal is met".to_owned(),
        2 => "Run the mission and check that both goals are met".to_owned(),
        goals => format!("Run the mission and check that all {goals} goals are met"),
    });
    if let Some(corrector) = facts.corrector.as_ref().filter(|_| facts.has_target) {
        out.push(format!(
            "Lower {corrector} max iterations to 3 so I can see a failure"
        ));
    }
    out.push(if facts.has_target {
        "Explain the Target block".to_owned()
    } else if facts.has_optimize {
        "Explain the Optimize block".to_owned()
    } else {
        "Explain the mission sequence".to_owned()
    });
    out
}

impl MainWindow {
    /// Keeps the panel's suggestions up to date as the mission, its resources and its runs
    /// change.
    pub(crate) fn agent_watch_mission(&mut self, cx: &mut Context<Self>) {
        cx.observe(&self.mission_book.tree, |this, _, cx| {
            this.agent_show_mission(cx);
        })
        .detach();
        cx.observe(&self.resource_book.tree, |this, _, cx| {
            this.agent_show_mission(cx);
        })
        .detach();
        cx.observe(&self.output_tree, |this, _, cx| this.agent_show_mission(cx))
            .detach();
        self.agent_show_mission(cx);
    }

    fn agent_show_mission(&mut self, cx: &mut Context<Self>) {
        let name = self.mission_name().map(str::to_owned);
        let offered = suggestions(&self.mission_facts(cx));
        self.agent_panel.update(cx, |panel, cx| {
            panel.set_mission_context(name, offered, cx);
        });
    }

    fn mission_facts(&self, cx: &App) -> MissionFacts {
        let mut facts = MissionFacts {
            corrector: self
                .resource_book
                .tree
                .read(cx)
                .resources()
                .iter()
                .find(|resource| resource.type_name == CORRECTOR_TYPE)
                .map(|resource| resource.name.clone()),
            last_run_not_converged: self.newest_run_outcome(cx) == Some(RunOutcome::NotConverged),
            ..MissionFacts::default()
        };
        facts.read_commands(self.mission_book.tree.read(cx).commands());
        facts
    }

    /// How the newest listed run of the open mission ended.
    fn newest_run_outcome(&self, cx: &App) -> Option<RunOutcome> {
        let mission = self.runner.as_ref()?.mission_relative_path()?;
        let OutputTreeState::Filled(runs) = self.output_tree.read(cx).state() else {
            return None;
        };
        sorted_runs_newest_first(runs)
            .into_iter()
            .find(|run| run.mission_name == mission)
            .map(|run| run.outcome)
    }
}

#[cfg(test)]
mod tests {
    use super::{MissionFacts, suggestions};

    #[test]
    fn nothing_is_offered_without_a_mission() {
        assert!(suggestions(&MissionFacts::default()).is_empty());
    }

    #[test]
    fn a_mission_with_no_goal_is_not_asked_about_goals() {
        let facts = MissionFacts {
            has_commands: true,
            ..MissionFacts::default()
        };
        assert_eq!(
            suggestions(&facts),
            [
                "Run the mission and summarize the result",
                "Explain the mission sequence",
            ]
        );
    }

    #[test]
    fn a_targeted_mission_is_asked_about_its_goals_and_solver() {
        let facts = MissionFacts {
            has_commands: true,
            goals: 2,
            has_target: true,
            corrector: Some("DC".to_owned()),
            last_run_not_converged: true,
            ..MissionFacts::default()
        };
        assert_eq!(
            suggestions(&facts),
            [
                "Why didn't the last run converge?",
                "Run the mission and check that both goals are met",
                "Lower DC max iterations to 3 so I can see a failure",
                "Explain the Target block",
            ]
        );
    }

    #[test]
    fn the_goal_count_is_worded() {
        let with_goals = |goals| {
            suggestions(&MissionFacts {
                has_commands: true,
                goals,
                ..MissionFacts::default()
            })
            .remove(0)
        };
        assert_eq!(
            with_goals(1),
            "Run the mission and check that the goal is met"
        );
        assert_eq!(
            with_goals(3),
            "Run the mission and check that all 3 goals are met"
        );
    }
}
