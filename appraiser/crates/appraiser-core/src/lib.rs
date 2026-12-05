//! Platform-neutral core of the appraiser: item-text parser, mod line to trade stat matcher,
//! trade2 request builder, browser link and listing summary.
//!
//! This crate does no I/O: no files, no clock, no network. Everything it needs is passed in.

pub mod detail;
pub mod endgame;
pub mod exchange;
pub mod identify;
pub mod item;
pub mod lang;
pub mod link;
pub mod msg;
pub mod ninja;
pub mod num;
pub mod pack;
pub mod price;
pub mod pseudo;
pub mod query;
pub mod related;
pub mod reward;
pub mod stats;
pub mod text;
pub mod tiers;
pub mod uniques;
pub mod version;
pub mod zh_intl;

pub use item::{parse, Item, Modifier, ParseError};
pub use num::Num;
pub use pack::Pack;
