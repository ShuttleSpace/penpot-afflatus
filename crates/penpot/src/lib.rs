//! Penpot Gateway: capability-gated adapter, change set compiler, apply engine, review loop
//! and baseline freeze.
//!
//! Every remote call goes through [`bridge::PenpotBridge`], which drives the official Penpot MCP
//! plugin bridge in a headless browser. Nothing here speaks Penpot's HTTP API directly and no raw
//! `execute_code` is ever exposed: only the operation types in
//! [`capability::OPERATION_ALLOWLIST`] are compiled and sent.
pub mod apply;
pub mod baseline;
pub mod bridge;
pub mod capability;
pub mod changeset;
pub mod inspect;
pub mod review;
pub mod session;
pub mod snapshot;

pub use capability::{CapabilityError, CapabilityMatrix, CAPABILITY_UNAVAILABLE};
pub use session::{CredentialStore, KeychainStore, MemoryStore, SessionRef};
