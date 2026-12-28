# Changelog

## Unreleased

The protocol implementation was rewritten according to the PC programmer's guide.

### Added

- SI-Card5, SI-Card6 and SI-Card6* can be read. This has not been tested with real cards yet.
- `Reader::from_stream` connects over any stream, like a serial port that is forwarded over TCP.
- `Reader::system_configuration` returns the configuration of the station.
- `CardPunch::station_code` and `CardPunch::backup_address`.
- `Error::is_recoverable` tells whether an operation is worth repeating.
- `StartOrFinishPunch` has methods to access the time, day, week and code of both variants.

### Changed

- `day_of_week` and `week_counter` of all punches are optional, because an SI-Card5 does not store them.
- The `time` of a `Punch` is optional. Punches without a valid time were left out before, or prevented reading the card.
- `CardPunch::card` is optional, because punches can be caused by external triggers.
- `CardType` and the error types are non-exhaustive, and have new variants.
- A command that the station rejected is reported as `Error::CommandRejected`, a message of a wrong length always as
  `DecoderError::InvalidMessageLength`, and any IO error as `Error::IoError`. `DecoderError::InvalidChecksum` and
  `DecoderError::InvalidPunchTime` have different fields. `EncoderError` and other unused variants were removed.
- `poll_card` and the like fail with `Error::NotHandshakeMode` if the station sends out card data on its own.
- `auto_connect` returns the reason why a station could not be used, instead of `Error::NoReaderDetected`.
- The Tokio runtime needs to have time enabled, in addition to IO.
- Rust 1.83 or newer is required.
- `libudev` is not required anymore, unless the feature of the same name is enabled.
- Only the blocks of a card that contain data are read, which makes it faster.
- Transmission errors while reading a card are retried.

### Fixed

- Receiving a message in several parts could panic.
- After a rejected command or unexpected bytes, every further operation failed. After a corrupted message, the next one
  failed with `Error::PortClosed`.
- Connecting to a station that does not respond waited forever, and never tried the low baud rate. In consequence,
  `auto_connect` could also wait forever.
- Connecting failed if the station has an unknown model, or contains an invalid date.
- Punches on a Sunday were reported as Thursday.
- Fractions of a second were slightly too high, by up to a whole 4 ms.
- Reading the owner data failed if the card contains none, or characters like "ü" in ISO 8859-1.
- `poll_punch` failed for external triggers, and if any other message was received.
- Letters of code page 437 in the owner data were decoded incorrectly.
- Stations in the "beacon readout" mode were rejected.
- `beep_until_card_removed` sends the acknowledgement as a single byte, as specified.
