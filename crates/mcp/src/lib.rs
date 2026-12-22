//! MCP transport adapter: static `di_*` catalog, Application-backed dispatch,
//! grant-checked tools and resources, authenticated stdio and loopback transports.
pub mod auth;
pub mod catalog;
pub mod dto;
pub mod executor;
pub mod server;
pub mod transport;

pub use auth::{authorize_resource, authorize_tool, Caller, TransportAuth};
pub use catalog::{
    catalog, find, names, Access, ToolSpec, FORBIDDEN_TOOLS, HUMAN_ONLY_TOOLS, RESOURCE_TEMPLATES,
};
pub use executor::{dispatch, ToolExecutor};
pub use server::McpServer;
pub use transport::{serve_loopback, serve_stdio};
