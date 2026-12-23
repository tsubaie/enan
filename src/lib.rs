#![deny(clippy::disallowed_methods)]

pub mod actions;
pub mod ai;
mod app;
pub mod config;
pub mod console;
pub mod events;
pub mod http;
pub mod jobs;
pub mod listeners;
pub mod mail;
pub mod mcp;
pub mod models;
pub mod notifications;
pub mod routes;
#[path = "../database/seeders/mod.rs"]
pub mod seeders;
pub mod services;
pub mod support;
pub mod testing;

pub use app::{configure, create};
