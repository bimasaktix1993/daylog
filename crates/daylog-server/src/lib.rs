#![deny(clippy::unwrap_used)]
#![cfg_attr(test, allow(clippy::unwrap_used))]

pub mod admin;
pub mod ai_gateway;
pub mod ai_phase2;
pub mod auth;
pub mod collaboration;
pub mod comparator;
pub mod dashboard;
pub mod diary;
pub mod error;
pub mod external_idp;
pub mod health;
pub mod integrations_api;
pub mod legacy_migration;
pub mod mcp_server;
pub mod middleware;
pub mod notifications;
pub mod observability;
pub mod org_sync;
pub mod pull_and_push;
pub mod router;
pub mod sales_context;
pub mod search;
pub mod semantic_search;
pub mod standalone_auth;
pub mod state;
pub mod voice;
pub mod workers;
