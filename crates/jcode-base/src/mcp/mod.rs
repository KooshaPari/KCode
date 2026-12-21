//! MCP (Model Context Protocol) client implementation
//!
//! Connects to MCP servers via JSON-RPC over stdio, Streamable HTTP, or legacy
//! HTTP+SSE. Remote servers support static headers and explicit OAuth login.
//! Supports shared server pools so multiple sessions reuse the same
//! MCP server processes instead of spawning duplicates.

pub mod budget;
mod client;
mod manager;
pub mod oauth;
pub mod pool;
mod protocol;
mod remote;
pub mod schema_cache;
mod tool;

pub use client::{
    DEFAULT_MCP_REQUEST_TIMEOUT, McpClient, McpHandle, interactive_connect, request_timeout_for,
};
pub use manager::McpManager;
pub use pool::{SharedMcpPool, get_shared_pool, init_shared_pool};
pub use protocol::*;
pub use schema_cache::{McpSchemaCache, fingerprint_config};
pub use tool::{
    McpTool, create_mcp_tools, create_mcp_tools_from_cached, create_mcp_tools_from_cached_many,
<<<<<<< HEAD
    dispatch_name, dispatch_names, strip_injected_intent, take_accept_large_output,
||||||| 752df77d3
pub use tool::{McpTool, create_mcp_tools, create_mcp_tools_from_cached, dispatch_name};
=======
    dispatch_name, dispatch_names, take_accept_large_output,
>>>>>>> origin/feat/desktop-canvas-journal
};
