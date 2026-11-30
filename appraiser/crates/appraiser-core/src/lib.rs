//! Platform-neutral core of the appraiser: item-text parser, mod line to trade stat matcher,
//! trade2 request builder, browser link and listing summary.
//!
//! This crate does no I/O: no files, no clock, no network. Everything it needs is passed in.

pub mod item;
pub mod link;
pub mod num;
pub mod pack;
pub mod price;
pub mod query;
pub mod stats;
pub mod text;

pub use item::{parse, Item, Modifier, ParseError};
pub use num::Num;
pub use pack::Pack;
