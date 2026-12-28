//! The "extended" protocol of the series 7/8 stations, as described in the PC programmer's guide.

pub mod command;
mod crc;
pub mod frame;
pub mod message;
pub mod system_configuration;

/// The size of the packages in which a card is read.
pub const BLOCK_SIZE: usize = 128;

pub type Block = [u8; BLOCK_SIZE];
