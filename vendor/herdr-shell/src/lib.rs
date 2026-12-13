//! Vendored herdr-shell (refs #193).
//!
//! Headless build (default in hr): leaf runtime modules plus
//! semantic spec/snapshot/value and the headless QuickJS runtime
//! seam. GPUI-coupled modules (engine, materialize, root, dock,
//! view, entities, component registry, typings) are cfg'd out,
//! NOT stubbed: their source stays in tree for upstream sync,
//! but they do not compile or link in hr's headless graph. This
//! is not full runtime compatibility yet; ratatui-shell consumes
//! the semantic seam for a simple mod path (refs #193 PR3).
//!
//! With `--features gpui`, the original upstream crate root
//! (`lib_gpui.rs`) is included unchanged.

pub mod core_types;

#[cfg(feature = "gpui")]
include!("lib_gpui.rs");

#[cfg(not(feature = "gpui"))]
pub(crate) mod capability;
#[cfg(not(feature = "gpui"))]
pub(crate) mod error;
#[cfg(not(feature = "gpui"))]
pub mod host_modules;
#[cfg(not(feature = "gpui"))]
pub mod metrics;
#[cfg(not(feature = "gpui"))]
pub mod policy;
#[cfg(not(feature = "gpui"))]
pub(crate) mod process;
#[cfg(not(feature = "gpui"))]
pub(crate) mod storage;
#[cfg(not(feature = "gpui"))]
#[allow(dead_code)] // semantic layer ahead of materializer
pub mod snapshot;
#[cfg(not(feature = "gpui"))]
#[allow(dead_code)] // semantic layer ahead of materializer
pub mod spec;
#[cfg(not(feature = "gpui"))]
#[allow(dead_code)] // semantic layer ahead of materializer
pub mod value;
#[cfg(all(not(feature = "gpui"), feature = "quickjs"))]
pub mod headless_runtime;

#[cfg(not(feature = "gpui"))]
pub use anyhow;
#[cfg(not(feature = "gpui"))]
pub use capability::{Capabilities, ExecuteGrant, HttpRequestGrant, NetworkGrant};
#[cfg(not(feature = "gpui"))]
pub use error::ShellError;
#[cfg(not(feature = "gpui"))]
pub use host_modules::{
    HostArguments, HostError, HostModule, HostObject, HostResult, HostValue, RESERVED_SPECIFIERS,
};
#[cfg(not(feature = "gpui"))]
pub use metrics::RuntimeMetrics;
#[cfg(not(feature = "gpui"))]
pub use core_types::{ComponentId, ComponentPayload, EntityHandle, RecordedComponentMethod};
#[cfg(not(feature = "gpui"))]
pub use snapshot::RenderSnapshot;

#[cfg(not(feature = "gpui"))]
pub fn set_capabilities(capabilities: Capabilities) {
    capability::install(capabilities);
}
