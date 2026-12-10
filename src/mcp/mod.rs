//! The MCP server: an AI assistant builds, views and tests circuits
//! (`docs/mcp-server.md`, #104).
//!
//! The tools themselves are the workbench ([`crate::workbench`]), which
//! has no protocol and no app in it; this module is what is particular to
//! the server:
//!
//! - [`app`] – the app side: the open workspace of a running app served
//!   to a session, edits written back as undo steps, the transport.
//! - [`server`] – the tools over the Model Context Protocol (feature
//!   `mcp`; the `gatequest-mcp` program serves them on stdio).
//! - [`http`] – the same over HTTP on this machine, with a token: how the
//!   running game (`--mcp`) is reached.
//!
//! The workbench modules are re-exported here under their old paths
//! (`gate_quest::mcp::suite`, `crate::mcp::batch`, ...).

pub use crate::workbench::{
    batch, chips, compiled, import, memfile, rig, run, session, suite, testing, view,
};

pub mod app;
#[cfg(feature = "mcp")]
pub mod http;
#[cfg(feature = "mcp")]
pub mod server;

#[cfg(test)]
mod tests;
