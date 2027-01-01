//! Shared execution engine for the terminal and desktop clients.
mod agent;
pub mod config;
pub mod free_providers;
pub mod provider_pool;
pub mod oauth_login;
pub mod context;
pub mod dispatch;
pub mod engine;
pub mod ext;
pub mod git;
pub mod harness;
pub mod legal;
pub mod llm;
pub mod pro;
pub mod tools;

#[cfg(test)]
mod phase2_tests;

pub use context::repo_map::RepoMap;
pub use engine::Engine;
pub use ext::{mcp, skills::Skills, Extensions};
pub use git::shadow::Shadow as GitShadow;
pub use harness::engine::{HarnessEngine, HarnessEvent};
pub use llm::router::SmartRouter;
pub use pro::runtime::License as ProRuntime;
pub use tools::patcher as FuzzyPatcher;
