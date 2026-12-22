//! MCP server over the `app-core` actions.
//!
//! Tools come from `app_core::actions::list_actions()`, so the list is never
//! written twice. Each call runs on an `ActionSession::mcp_handle()`. A call
//! that needs approval is handed to an [`Approver`], which the app implements.
//! The server never approves a request by itself.

#![forbid(unsafe_code)]

mod approval;
mod error;
mod listener;
mod output;
mod serve;
mod server;
mod socket_files;
mod token;
mod tools;

pub use approval::{ApprovedRun, Approver, BoxedFuture, Verdict};
pub use error::SocketError;
pub use listener::{
    DEFAULT_MAX_CLIENTS, DEFAULT_MAX_PENDING, DEFAULT_TOKEN_WAIT, McpSocket, Options,
};
pub use serve::serve;
pub use server::{DEFAULT_APPROVAL_LIMIT, McpServer};
pub use socket_files::{SOCKET_FILE_NAME, TOKEN_FILE_NAME, default_folder};
pub use token::{TOKEN_LEN, Token};
pub use tools::{action_name, tool_list};
