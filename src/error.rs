use crate::card::Card;

/// Anything that can go wrong while talking to a station.
#[derive(thiserror::Error, Debug)]
#[non_exhaustive]
pub enum Error {
    /// The serial port could not be listed, opened or configured.
    #[error("Serial port error: {0}")]
    SerialPortError(#[from] tokio_serial::Error),
    /// Reading from or writing to the station failed.
    #[error("IO error: {0}")]
    IoError(#[from] std::io::Error),
    /// The station sent something that could not be understood.
    #[error("Decoder error: {0}")]
    DecoderError(#[from] DecoderError),
    /// The station did not answer a command in time.
    #[error("The station did not respond in time")]
    Timeout,
    /// The station answered a command with NAK.
    #[error("The station rejected the command")]
    CommandRejected,
    /// The connection was closed, for example because the station was unplugged.
    #[error("Port closed")]
    PortClosed,
    /// No connected USB device identifies itself as a SPORTident station.
    #[error("No reader detected")]
    NoReaderDetected,
    /// The card was removed before all of its data was read.
    #[error("Card removed while reading data")]
    CardRemovedWhileReadingData,
    /// The card was recognized, but this crate cannot interpret its data.
    #[error("Reading {:?} cards is not supported (card number: {})", .0.card_type, .0.number)]
    UnsupportedCard(Card),
    /// The station is not programmed to use the extended protocol.
    #[error(
        "This feature only supports stations in \"Extended Protocol\" mode. Switch mode first"
    )]
    NotExtendedProtocolMode,
    /// The station is not programmed to read out cards.
    #[error("Station must be in 'Read SI cards' operating mode! Change operating mode first.")]
    NotReadoutMode,
    /// The station is programmed to send card data on its own, without announcing the card first.
    #[error("This feature only supports stations in \"Handshake\" mode. Switch mode first")]
    NotHandshakeMode,
    /// The station is not programmed to send out punches.
    #[error("This feature only supports stations in \"Auto Send\" mode. Switch mode first")]
    NotAutoSendMode,
}

impl Error {
    /// Whether only the current card or message was affected.
    ///
    /// If so, the [`Reader`](crate::Reader) is still usable and the operation can simply be
    /// repeated. Otherwise repeating it is pointless: the connection is lost, or the station has to
    /// be programmed differently.
    #[must_use]
    pub const fn is_recoverable(&self) -> bool {
        matches!(
            self,
            Self::DecoderError(_)
                | Self::Timeout
                | Self::CommandRejected
                | Self::CardRemovedWhileReadingData
                | Self::UnsupportedCard(_)
        )
    }
}

/// The station sent something that could not be understood.
#[derive(thiserror::Error, Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum DecoderError {
    /// A message stopped halfway.
    #[error("Received an incomplete message")]
    IncompleteMessage,
    /// A message was not terminated by ETX.
    #[error("Invalid end byte ({0:#04x})")]
    InvalidEndByte(u8),
    /// A message was corrupted on its way.
    #[error("Invalid checksum (expected: {expected:#06x}, found: {found:#06x})")]
    InvalidChecksum {
        /// The checksum of the received data.
        expected: u16,
        /// The checksum which was sent along with the data.
        found: u16,
    },
    /// A message is too short, or has a length that is impossible for its kind.
    #[error("Message {command:#04x} has an invalid length of {length} bytes")]
    InvalidMessageLength {
        /// The command code of the message.
        command: u8,
        /// The length of the message's parameters.
        length: usize,
    },
    /// No card has this number.
    #[error("Invalid card number: {0}")]
    InvalidCardNumber(u32),
    /// The time of a punch does not exist.
    #[error("Invalid punch time ({0} seconds after noon or midnight)")]
    InvalidPunchTime(u16),
}

/// The result of an operation on a station.
pub type Result<T> = std::result::Result<T, Error>;
