#![doc = include_str!("../README.md")]
#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![warn(clippy::pedantic, clippy::nursery, clippy::cargo)]
#![allow(clippy::module_name_repetitions)]
#![allow(clippy::multiple_crate_versions)]
#![allow(clippy::missing_errors_doc)]

pub use card::{
    Card, CardOwnerData, CardPunch, CardReadout, CardType, DayOfWeek, Punch, StartOrFinishPunch,
    SubSecondPunch, WeekCounter,
};
pub use error::{DecoderError, Error, Result};
pub use protocol::system_configuration::{
    Model, ProtocolConfiguration, PunchFeedback, Si6CardBlocks, SrrChannel, StationMode,
    StationProgram, SystemConfiguration,
};
pub use reader::Reader;
pub use tokio_serial::SerialStream;

mod card;
mod connection;
mod error;
mod protocol;
mod reader;
