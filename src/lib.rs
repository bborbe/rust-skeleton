//! The service as a library, so that tests can build the router and the server
//! without starting the binary.

pub mod config;
pub mod health;
pub mod logging;
pub mod metrics;
pub mod router;
pub mod server;
