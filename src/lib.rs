//! What Forever Trade Desk does behind its window.

#![forbid(unsafe_code)]

pub mod fair_price;
pub mod forever_trading;
pub mod game;
pub mod items;
pub mod market;
pub mod saved_file;
pub mod storage;
pub mod watch;

#[cfg(test)]
mod test_folder;
