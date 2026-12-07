//! A `bulloak` backend for Aptos Move tests.
//!
//! `bulloak-aptos-move` turns a `bulloak-syntax` AST into a `#[test_only]`
//! Move module with one `#[test]` function per branch. See [`aptos`].
//!
//! The other modules are still the Solidity code copied from
//! `bulloak-foundry`. They will be replaced as the Move backend grows.

pub mod aptos;
pub mod check;
pub mod config;
pub mod constants;
pub mod hir;
pub mod scaffold;
pub mod sol;

pub use check::violation::{self, Violation, ViolationKind};
