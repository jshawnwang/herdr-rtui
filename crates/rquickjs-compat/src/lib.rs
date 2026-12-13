//! Compatibility facade for LLRT dependencies naming `rquickjs`.
//!
//! The workspace root patches crates.io `rquickjs` to this local
//! package. Its `upstream` dependency uses exactly the same
//! source and revision as ratatui-shell's `quickjs-jit`
//! dependency so LLRT and the host share Rust types and a
//! single VM. All APIs are re-exported without runtime
//! conversion; this facade is not published. Same pattern as
//! herdr-app's `crates/herdr-shell/rquickjs-compat`.

#![no_std]

pub use upstream::*;
