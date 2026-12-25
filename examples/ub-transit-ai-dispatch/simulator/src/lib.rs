//! Peace Avenue bus-bunching simulator with rule-based and LLM-assisted headway dispatch.
//!
//! * [`sim`] and [`controllers`]: the deterministic, CPU-only simulation and the three dispatch modes.
//! * [`llm`]: the Ollama client that mode C uses for dispatch decisions.
//! * [`knowledge`]: playbook retrieval (pgvector + CPU embeddings, or keyword fallback) and the audit log.
//! * [`runner`] and [`server`]: the accelerated clock that runs all modes side by side, and the HTTP API.

pub mod config;
pub mod controllers;
pub mod corridor;
pub mod eval;
pub mod knowledge;
pub mod llm;
pub mod rng;
pub mod route;
pub mod runner;
pub mod scenario;
pub mod server;
pub mod sim;

/// Round to one decimal place, for display and JSON.
pub fn r1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

/// Round to two decimal places.
pub fn r2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}
