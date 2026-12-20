//! Portable design documents and undoable edits for Agent Canvas.
//!
//! World and layer coordinates are in design pixels. Camera, pointer, and OS state
//! belong to the client. Every child uses its parent's top-left as its origin.
#![forbid(unsafe_code)]
mod agent;
pub mod brand;
mod document;
mod logo;
mod logo_lint;
pub use agent::*;
pub use logo::*;
mod edit;
pub mod example;
pub mod export;
mod geometry;
mod history;
mod layout;
pub mod lint;
pub mod markdown;
mod product;
mod surfaces;
pub use surfaces::*;
mod vector;
pub use product::*;

pub use document::*;
pub use edit::*;
pub use geometry::*;
pub use history::*;
pub use layout::*;
pub use vector::*;
pub mod training;
