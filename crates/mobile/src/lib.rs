//! The native library behind the Android app: YouTube Music, the queue and the playback engine the
//! desktop app uses, without its screens.
//!
//! Android calls in through [`Core`] and hears back through [`Listener`]. Every network call runs
//! on this library's own tokio runtime, whatever thread it was made from.

#[cfg(target_os = "android")]
mod android;
mod core;
mod downloads;
mod imports;
mod model;

pub use crate::core::{Core, Failure, Listener};
pub use crate::model::*;

uniffi::setup_scaffolding!();
