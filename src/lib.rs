//! What Forever Trade Desk does, and what its window shows.

#![forbid(unsafe_code)]

pub mod clock;
pub mod dashboard;
pub mod desk;
pub mod fair_price;
pub mod forever_trading;
pub mod game;
pub mod items;
pub mod market;
pub mod saved_file;
pub mod search;
pub mod signals;
pub mod storage;
pub mod system;
pub mod watch;
pub mod window;

#[cfg(test)]
mod test_folder;
#[cfg(test)]
mod test_zone;
mod words;
