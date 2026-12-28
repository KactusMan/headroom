//! Headroom's engine: scan a drive, explain what is on it, and remove only what is safe to remove.
//!
//! The order of trust is: [`rules`] and [`scan`] *suggest*, [`guard`] *decides*, [`clean`] *acts*.
//! Nothing is ever deleted without passing [`guard`] again at the moment of deletion.

pub mod apps;
pub mod clean;
pub mod explain;
pub mod guard;
pub mod history;
pub mod places;
pub mod recycle;
pub mod review;
pub mod rules;
pub mod scan;
pub mod session;
pub mod sys;
pub mod usage;
