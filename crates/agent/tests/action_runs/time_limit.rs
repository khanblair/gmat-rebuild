//! The session's time limit ends a run wait, even when the wait's own limit is
//! longer. Uses the helpers of the parent module `action_runs`.

use std::time::Instant;

use agent::{Limit, SessionConfig};

use super::*;

#[tokio::test]
async fn session_time_limit_ends_the_wait_and_the_run_is_not_called_finished() {
    let env = TestEnv::new("session-limit");
    let launcher = FakeLauncher::default();
    let session = env.session(&launcher);
    let desk = ApprovalDesk::new();
    let (link, mut rx) = link();
    let provider = Scripted::new(vec![
        Script::reply(&[], call_reply(&[("run_start", start_args())])),
        Script::reply(&[], text_reply("unused")),
    ]);
    // The wait alone would last 60 s, far past the session's 300 ms limit.
    let tools = ActionTools::new(session.agent_handle(), desk.clone(), link.stop.clone())
        .with_run_timing(Duration::from_secs(60), Duration::from_millis(10));
    let limit = Duration::from_millis(300);
    let config = SessionConfig {
        max_wall_time: Some(limit),
        ..fast_config()
    };
    let mut seen = Vec::new();
    let driver = async {
        approve_next(&desk, &session, &mut rx, &mut seen).await;
        wait_for_launches(&launcher, 1).await;
    };
    let began = Instant::now();
    let (outcome, ()) = tokio::join!(
        run_session(
            &provider,
            &tools,
            vec![Message::User("start".into())],
            &config,
            &link
        ),
        driver
    );
    assert!(
        began.elapsed() < Duration::from_secs(10),
        "the wait outlived the limit"
    );
    assert_eq!(outcome.reason, EndReason::Limit(Limit::WallTime(limit)));
    assert_eq!(tools.started_runs().len(), 1);
    let result = results(&outcome)[0];
    assert!(
        result.content.contains("\"wait\":\"time-limit\""),
        "{}",
        result.content
    );
    // The run is still live, so the answer must not say it finished.
    assert!(
        result.content.contains("\"live\":true"),
        "{}",
        result.content
    );
    end_run(&launcher, 0).await;
}
