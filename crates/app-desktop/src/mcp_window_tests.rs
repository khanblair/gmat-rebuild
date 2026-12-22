//! Window tests for the MCP socket: a real socket in a temp folder, a raw MCP client over
//! newline-delimited JSON, and the approval card in the agent panel. Nothing here touches the
//! real MCP folder, and no provider or network is used.

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use gpui_kit::{Entity, TestAppContext, VisualTestContext};
use mcp::{SOCKET_FILE_NAME, TOKEN_FILE_NAME};
use serde_json::{Value, json};
use ui::components::{ApprovalDecision, ApprovalState, DiffContent};

use crate::agent_window_support::{
    approval_card, decide, edit_args, edit_script, open_mission_window, session_pending,
};
use crate::mcp_wiring::{McpFolderOverride, mcp_card_id, mcp_queued, mcp_socket_started};
use crate::run_test_support::{
    FakePlan, LiveEnv, ScriptedLauncher, pump_until, pump_until_with_timeout,
};
use crate::shell::MainWindow;

/// Longest a test waits for the socket or a reply.
pub(crate) const WAIT: Duration = Duration::from_secs(10);

/// A folder under the system temp folder, removed when the test ends.
pub(crate) struct TempFolder(pub(crate) PathBuf);

impl TempFolder {
    pub(crate) fn new(label: &str) -> Self {
        let name = format!("mcp-{label}-{}", std::process::id());
        Self(std::env::temp_dir().join(name))
    }
}

impl Drop for TempFolder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A raw MCP client: sends the token line, then JSON-RPC messages.
pub(crate) struct Client {
    pub(crate) writer: UnixStream,
    reader: BufReader<UnixStream>,
    next_id: u64,
}

impl Client {
    /// Changes how long a read waits for a reply. A test that waits on simulated time needs more
    /// than `WAIT` of real time.
    pub(crate) fn with_read_timeout(self, wait: Duration) -> Self {
        let _ = self.reader.get_ref().set_read_timeout(Some(wait));
        self
    }

    pub(crate) fn connect(folder: &Path) -> Self {
        let mut writer = UnixStream::connect(folder.join(SOCKET_FILE_NAME)).expect("connect");
        let token = fs::read_to_string(folder.join(TOKEN_FILE_NAME)).expect("token file");
        writeln!(writer, "{}", token.trim()).expect("send token");
        let reading = writer.try_clone().expect("clone socket");
        reading.set_read_timeout(Some(WAIT)).expect("read timeout");
        Self {
            writer,
            reader: BufReader::new(reading),
            next_id: 1,
        }
    }

    pub(crate) fn send(&mut self, value: &Value) {
        writeln!(self.writer, "{value}").expect("write message");
    }

    /// Sends a request and returns the reply with the same id.
    pub(crate) fn call(&mut self, method: &str, params: Value) -> Value {
        let id = self.next_id;
        self.next_id += 1;
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        loop {
            let mut line = String::new();
            self.reader.read_line(&mut line).expect("read reply");
            let value: Value = serde_json::from_str(&line).expect("reply is JSON");
            if value.get("id") == Some(&json!(id)) {
                return value;
            }
        }
    }

    pub(crate) fn initialize(&mut self) {
        self.call(
            "initialize",
            json!({
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": {"name": "test-client", "version": "0.0.0"}
            }),
        );
        self.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
    }
}

/// Starts a client call on its own thread, since the reply waits for the card.
pub(crate) fn edit_call(client: Client) -> JoinHandle<Value> {
    tool_call(client, "script_edit", edit_args())
}

/// Starts a `tools/call` on its own thread, since the reply may wait for a card.
pub(crate) fn tool_call(
    mut client: Client,
    name: &'static str,
    arguments: Value,
) -> JoinHandle<Value> {
    std::thread::spawn(move || {
        client.initialize();
        client.call("tools/call", json!({"name": name, "arguments": arguments}))
    })
}

/// True when the reply is a tool error.
pub(crate) fn is_tool_error(reply: &Value) -> bool {
    reply["result"]["isError"].as_bool().unwrap_or(false)
}

/// Opens the window on the test mission with the MCP socket in `folder`.
pub(crate) fn open_with_socket<'a>(
    cx: &'a mut TestAppContext,
    label: &str,
    folder: &Path,
) -> (LiveEnv, Entity<MainWindow>, &'a mut VisualTestContext) {
    let override_folder = folder.to_path_buf();
    cx.update(|cx| cx.set_global(McpFolderOverride(override_folder)));
    let (env, shell, cx) =
        open_mission_window(cx, label, None, ScriptedLauncher::new(FakePlan::Complete));
    pump_until(cx, &shell, mcp_socket_started);
    (env, shell, cx)
}

/// Polls `check` on the test thread until it holds, or panics after `WAIT`.
pub(crate) fn wait_for(what: &str, check: impl Fn() -> bool) {
    let deadline = Instant::now() + WAIT;
    while !check() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[gpui_kit::test]
fn mcp_client_lists_tools_and_edit_waits_for_the_card(cx: &mut TestAppContext) {
    let folder = TempFolder::new("allow");
    let (env, shell, cx) = open_with_socket(cx, "mcp-allow", &folder.0);
    let token = fs::read_to_string(folder.0.join(TOKEN_FILE_NAME)).expect("token");

    let mut client = Client::connect(&folder.0);
    client.initialize();
    let listed = client.call("tools/list", json!({}));
    let names: Vec<&str> = listed["result"]["tools"]
        .as_array()
        .expect("tool list")
        .iter()
        .filter_map(|tool| tool["name"].as_str())
        .collect();
    assert!(names.contains(&"script_edit"), "script_edit is listed");
    assert!(
        !names.iter().any(|name| name.contains("mode")),
        "no tool changes the permission mode"
    );
    drop(client);

    let call = edit_call(Client::connect(&folder.0));
    pump_until(cx, &shell, |this| mcp_card_id(this).is_some());
    let (id, card) = cx.update(|_, cx| {
        let this = shell.read(cx);
        (mcp_card_id(this), approval_card(this))
    });
    let id = id.expect("card id");
    let card = card.expect("approval card");
    assert!(
        card.arguments
            .iter()
            .any(|(name, value)| name == "Source" && value == "MCP client"),
        "card says it comes from an MCP client"
    );
    assert!(
        !format!("{:?}", card.arguments).contains(token.trim()),
        "no token in the card"
    );
    match &card.diff {
        DiffContent::Text { before, after } => {
            assert!(before.contains("Sat;"), "diff shows the old text");
            assert!(after.contains("Sat2;"), "diff shows the new text");
        }
        other => panic!("expected a text diff, got {other:?}"),
    }
    assert!(!edit_script(&env).contains("Sat2;"), "not written yet");

    decide(&shell, cx, &id, ApprovalDecision::Allow);
    let reply = call.join().expect("client thread");
    assert!(!is_tool_error(&reply), "approved edit succeeds: {reply}");
    assert!(
        edit_script(&env).contains("Sat2;"),
        "approved edit was written"
    );
    pump_until(cx, &shell, |this| mcp_card_id(this).is_none());
}

#[gpui_kit::test]
fn refusing_an_mcp_request_rejects_it_and_leaves_the_file(cx: &mut TestAppContext) {
    let folder = TempFolder::new("refuse");
    let (env, shell, cx) = open_with_socket(cx, "mcp-refuse", &folder.0);
    let call = edit_call(Client::connect(&folder.0));
    pump_until(cx, &shell, |this| mcp_card_id(this).is_some());
    let id = cx
        .update(|_, cx| mcp_card_id(shell.read(cx)))
        .expect("card id");

    decide(&shell, cx, &id, ApprovalDecision::Refuse);
    let reply = call.join().expect("client thread");
    assert!(is_tool_error(&reply), "refused request is a tool error");
    assert!(edit_script(&env).contains("Sat;"), "file unchanged");
    pump_until(cx, &shell, |this| mcp_card_id(this).is_none());
    cx.update(|_, cx| {
        let state = approval_card(shell.read(cx)).map(|card| card.state);
        assert_eq!(state, Some(ApprovalState::Refused), "card reads refused");
        assert_eq!(session_pending(shell.read(cx)), 0, "session holds nothing");
    });
}

#[gpui_kit::test]
fn client_disconnect_removes_the_card_and_rejects_the_request(cx: &mut TestAppContext) {
    let folder = TempFolder::new("drop");
    let (env, shell, cx) = open_with_socket(cx, "mcp-drop", &folder.0);
    let client = Client::connect(&folder.0);
    let handle = client.writer.try_clone().expect("clone for shutdown");
    let call = edit_call(client);
    pump_until(cx, &shell, |this| mcp_card_id(this).is_some());

    let _ = handle.shutdown(Shutdown::Both);
    // The MCP library waits up to 5 seconds for unfinished calls before it cancels them, so
    // the card goes only after that.
    pump_until_with_timeout(cx, &shell, Duration::from_secs(15), |this| {
        mcp_card_id(this).is_none()
    });
    cx.update(|_, cx| {
        assert_eq!(session_pending(shell.read(cx)), 0, "session holds nothing");
    });
    assert!(edit_script(&env).contains("Sat;"), "file unchanged");
    let _ = call.join();
}

#[gpui_kit::test]
fn switching_mission_removes_the_card_and_stops_the_socket(cx: &mut TestAppContext) {
    let folder = TempFolder::new("switch");
    let (env, shell, cx) = open_with_socket(cx, "mcp-switch", &folder.0);
    let call = edit_call(Client::connect(&folder.0));
    pump_until(cx, &shell, |this| mcp_card_id(this).is_some());

    cx.update(|_, cx| shell.update(cx, |this, cx| this.agent_switch_mission(cx)));
    pump_until(cx, &shell, |this| mcp_card_id(this).is_none());
    let reply = call.join().expect("client thread");
    assert!(is_tool_error(&reply), "withdrawn request is a tool error");
    assert!(edit_script(&env).contains("Sat;"), "file unchanged");
    let socket = folder.0.join(SOCKET_FILE_NAME);
    wait_for("the socket file to go", || !socket.exists());
    assert!(
        !folder.0.join(TOKEN_FILE_NAME).exists(),
        "token file removed"
    );
}

#[gpui_kit::test]
fn second_mcp_request_waits_for_the_first_card(cx: &mut TestAppContext) {
    let folder = TempFolder::new("queue");
    let (_env, shell, cx) = open_with_socket(cx, "mcp-queue", &folder.0);
    let first = edit_call(Client::connect(&folder.0));
    pump_until(cx, &shell, |this| mcp_card_id(this).is_some());
    let second = edit_call(Client::connect(&folder.0));
    pump_until(cx, &shell, |this| mcp_queued(this) == 1);

    let first_id = cx
        .update(|_, cx| mcp_card_id(shell.read(cx)))
        .expect("first card");
    decide(&shell, cx, &first_id, ApprovalDecision::Refuse);
    assert!(is_tool_error(&first.join().expect("first client")));
    pump_until(cx, &shell, |this| {
        mcp_card_id(this).is_some_and(|id| id != first_id)
    });
    let second_id = cx
        .update(|_, cx| mcp_card_id(shell.read(cx)))
        .expect("second card");
    decide(&shell, cx, &second_id, ApprovalDecision::Refuse);
    assert!(is_tool_error(&second.join().expect("second client")));
    pump_until(cx, &shell, |this| mcp_card_id(this).is_none());
}
