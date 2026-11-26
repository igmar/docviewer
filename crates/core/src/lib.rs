//! Shared, GUI-free pieces of docview: format detection, Markdown rendering
//! and the document sandbox.

pub mod format;
pub mod markdown;
pub mod sandbox;

pub use format::Format;
