//! Renderer-neutral core types (refs #193 PR2).
//!
//! Semantic modules (`spec`, `snapshot`, `value`) must not name GPUI
//! types directly: the same description arena is the seam a GPUI
//! materializer and a Ratatui/headless adapter both consume. With
//! `--features gpui` these are the real GPUI types, so upstream
//! behavior is unchanged; headless they are small owned equivalents
//! with the same shape the semantic layer uses.

use std::{any::Any, fmt, sync::Arc};

/// Script-visible retained-state handle. The store that owns the
/// state is adapter-specific; the handle itself is just a number.
pub type EntityHandle = u64;

#[cfg(feature = "gpui")]
pub use gpui::{Axis, Hsla, Pixels, SharedString, Size};

#[cfg(not(feature = "gpui"))]
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SharedString(std::rc::Rc<str>);

#[cfg(not(feature = "gpui"))]
impl SharedString {
    pub fn as_bytes(&self) -> &[u8] {
        self.0.as_bytes()
    }
}

#[cfg(not(feature = "gpui"))]
impl std::ops::Deref for SharedString {
    type Target = str;
    fn deref(&self) -> &str {
        &self.0
    }
}

#[cfg(not(feature = "gpui"))]
impl From<&str> for SharedString {
    fn from(value: &str) -> Self {
        Self(std::rc::Rc::from(value))
    }
}

#[cfg(not(feature = "gpui"))]
impl From<String> for SharedString {
    fn from(value: String) -> Self {
        Self(std::rc::Rc::from(value.as_str()))
    }
}

#[cfg(not(feature = "gpui"))]
impl fmt::Display for SharedString {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[cfg(not(feature = "gpui"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Axis {
    Horizontal,
    Vertical,
}

#[cfg(not(feature = "gpui"))]
#[derive(Clone, Copy, Debug, Default, PartialEq, PartialOrd)]
pub struct Pixels(pub f32);

#[cfg(not(feature = "gpui"))]
impl From<Pixels> for f32 {
    fn from(value: Pixels) -> f32 {
        value.0
    }
}

#[cfg(not(feature = "gpui"))]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size<T> {
    pub width: T,
    pub height: T,
}

#[cfg(not(feature = "gpui"))]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hsla {
    pub h: f32,
    pub s: f32,
    pub l: f32,
    pub a: f32,
}

/// Registered-component identity, shared by spec and registry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ComponentId(u32);

impl ComponentId {
    pub fn new(raw: u32) -> Self {
        Self(raw)
    }
    pub fn as_u32(self) -> u32 {
        self.0
    }
}

/// Opaque adapter payload carried through a description.
#[derive(Clone)]
pub struct ComponentPayload(Arc<dyn Any + Send + Sync>);

impl ComponentPayload {
    pub fn new<T: Any + Send + Sync>(value: T) -> Self {
        Self(Arc::new(value))
    }
    pub fn downcast_ref<T: Any>(&self) -> Option<&T> {
        self.0.downcast_ref()
    }
}

impl fmt::Debug for ComponentPayload {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_tuple("ComponentPayload").finish()
    }
}

impl PartialEq for ComponentPayload {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// One recorded registered-component method call.
#[derive(Clone, Debug, PartialEq)]
pub struct RecordedComponentMethod {
    name: &'static str,
    payload: ComponentPayload,
}

impl RecordedComponentMethod {
    pub(crate) fn new(name: &'static str, payload: ComponentPayload) -> Self {
        Self { name, payload }
    }
    pub fn name(&self) -> &'static str {
        self.name
    }
    pub fn payload(&self) -> &ComponentPayload {
        &self.payload
    }
}

/// Application incarnation identity (moved from runtime.rs so
/// semantic modules can name it headless).
pub(crate) struct ApplicationGeneration {
    id: u64,
    active: std::cell::Cell<bool>,
    pub(crate) close_deadline: std::cell::Cell<Option<std::time::Instant>>,
}

impl ApplicationGeneration {
    pub(crate) fn new(id: u64) -> std::rc::Rc<Self> {
        std::rc::Rc::new(Self {
            id,
            active: std::cell::Cell::new(true),
            close_deadline: std::cell::Cell::new(None),
        })
    }
    pub(crate) fn id(&self) -> u64 {
        self.id
    }
    pub(crate) fn is_active(&self) -> bool {
        self.active.get()
    }
    pub(crate) fn retire(&self) {
        tracing::trace!(
            application_generation = self.id,
            "retiring shell application generation"
        );
        self.active.set(false);
    }
}

/// Debug name for a nullary style index. GPUI builds use the
/// reflection table; headless has no table, so it says so.
pub(crate) fn nullary_style_name(index: u16) -> String {
    #[cfg(feature = "gpui")]
    {
        crate::style::nullary_name(index).to_string()
    }
    #[cfg(not(feature = "gpui"))]
    {
        format!("<headless style {index}>")
    }
}
