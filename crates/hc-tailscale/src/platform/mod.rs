//! OS specifics behind one interface, upstream style: shared code
//! calls `platform::…` and has no `#[cfg]` of its own. Unix is the
//! verified platform; other platforms get plain errors (Windows
//! tailscaled LocalAPI is a named pipe — future work, see design doc).

#[cfg(unix)]
mod unix;
#[cfg(unix)]
pub use unix::*;

#[cfg(not(unix))]
mod stub;
#[cfg(not(unix))]
pub use stub::*;
