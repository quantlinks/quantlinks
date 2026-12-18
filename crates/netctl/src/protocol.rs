//! Local IPC request/response protocol re-exported from `net-api` to keep one
//! schema across daemon, CLI, and webview clients.

pub use net_api::{LocalCall, LocalRequest, LocalResponse};
