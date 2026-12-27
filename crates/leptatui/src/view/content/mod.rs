//! Textual and document-oriented terminal views.
//!
//! # Modules
//!
//! - [`code_block`] — Bordered syntax-highlighted source views.
//! - [`heading`] — Semantic heading levels and builders.
//! - [`paragraph`] — Wrapping semantic paragraph views.
//! - [`text`] — Plain inline text views.

pub(crate) mod code_block;
pub(crate) mod heading;
mod heading_graphics;
pub(crate) mod heading_run;
pub(crate) mod paragraph;
pub(crate) mod text;
