//! The action layer: the one place that defines what the app can do.

#![forbid(unsafe_code)]

mod action_dispatch;
mod action_fs;
mod action_search;
mod action_types;
pub mod actions;
mod atomic_write;
pub mod audit;
mod audit_rotation;
pub mod permissions;
pub mod run_store;
pub mod runs;
pub mod script_facts;
pub mod undo;
mod workspace_guard;
