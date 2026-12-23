//! The action layer: the one place that defines what the app can do.

#![forbid(unsafe_code)]

mod action_dispatch;
mod action_fs;
mod action_pending;
mod action_plots;
mod action_progress;
mod action_resource;
mod action_resource_types;
mod action_results;
mod action_results_types;
mod action_run;
mod action_run_types;
mod action_schemas;
mod action_search;
mod action_types;
mod action_user_write;
pub mod actions;
mod arg_digest;
mod atomic_write;
pub mod audit;
mod audit_rotation;
mod dir_handle;
pub mod engine_catalog;
pub mod permissions;
pub mod run_check;
mod run_follow;
pub mod run_log;
pub mod run_plots;
mod run_plots_grid;
pub mod run_progress;
pub mod run_registry;
pub mod run_store;
mod run_store_io;
pub mod runs;
pub mod safe_file;
pub mod script_facts;
mod script_lex;
mod script_resource_edit;
mod script_resources;
pub mod undo;
mod workspace_guard;
