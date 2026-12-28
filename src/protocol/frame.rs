//! Splits the received bytes into messages: `STX command length parameters CRC1 CRC0 ETX`.

use std::ops::Range;

use crate::error::DecoderError;
use crate::protocol::crc::crc;

/// Wakes up a sleeping station, which might miss this byte.
const WAKEUP: u8 = 0xff;
const STX: u8 = 0x02;
const ETX: u8 = 0x03;
const NAK: u8 = 0x15;
/// Tells a station in readout mode that the card was read successfully.
pub const ACK: u8 = 0x06;

/// Commands below this value belong to the old base protocol, which has a different structure.
const FIRST_EXTENDED_COMMAND: u8 = 0x80;

/// STX, command and length.
const HEADER_LENGTH: usize = 3;
/// CRC1, CRC0 and ETX.
const TRAILER_LENGTH: usize = 3;

#[derive(Debug, PartialEq, Eq)]
pub struct Frame {
    pub command: u8,
    pub parameters: Vec<u8>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Received<T> {
    Message(T),
    /// The station did not accept the last command.
    Nak,
}

/// Encodes a command. Its parameters must not be longer than 255 bytes.
pub fn encode(command: u8, parameters: &[u8]) -> Vec<u8> {
    let length = u8::try_from(parameters.len()).expect("the parameters fit into a single message");

    // STX is sent twice to make sure that the station detects it under all circumstances.
    let mut bytes = vec![WAKEUP, STX, STX];
    let checked = bytes.len();
    bytes.extend([command, length]);
    bytes.extend(parameters);
    bytes.extend(crc(&bytes[checked..]).to_be_bytes());
    bytes.push(ETX);
    bytes
}

/// Finds the messages in the received bytes.
#[derive(Debug, Default)]
pub struct Decoder {
    /// Received bytes which are not decoded yet.
    pub buffer: Vec<u8>,
    /// Whether the last bytes did not belong to a valid message.
    ///
    /// The next ones might then be the rest of a broken message, so that they can't be a NAK.
    is_disturbed: bool,
}

impl Decoder {
    /// Takes out the next message, or returns `None` if it has not completely arrived yet.
    ///
    /// Whatever is reported is removed from the buffer. This includes errors, so that decoding can
    /// continue with the message after a corrupted one.
    pub fn next(&mut self) -> Option<Result<Received<Frame>, DecoderError>> {
        loop {
            match *self.buffer.first()? {
                STX => {}
                NAK if !self.is_disturbed => {
                    self.buffer.remove(0);
                    return Some(Ok(Received::Nak));
                }
                WAKEUP => {
                    self.buffer.remove(0);
                    continue;
                }
                _ => {
                    self.discard_until_start();
                    continue;
                }
            }

            if *self.buffer.get(1)? < FIRST_EXTENDED_COMMAND {
                // Not the start of an extended message, but maybe a repeated STX.
                self.discard_until_start();
                continue;
            }

            let (length, result) = decode_at_start(&self.buffer)?;
            self.is_disturbed = result.is_err();
            if matches!(result, Err(DecoderError::InvalidEndByte(_))) {
                // The length can't be trusted, so the next message might already have started.
                self.discard_until_start();
            } else {
                // If the checksum is wrong, noise might have been taken for the start of a message, and
                // the actual message is a part of this one.
                let contained_message = match result {
                    Ok(_) => None,
                    Err(_) => self.find_message(1..length),
                };
                self.buffer.drain(..contained_message.unwrap_or(length));
            }
            return Some(result.map(Received::Message));
        }
    }

    /// Gives up on an incomplete message, because nothing was received for a while.
    ///
    /// Only complete messages are kept, as the others will not be completed either.
    pub fn discard_incomplete(&mut self) {
        let next_message = self.find_message(1..self.buffer.len());
        self.buffer
            .drain(..next_message.unwrap_or(self.buffer.len()));
        self.is_disturbed = false;
    }

    /// Finds the first position in the range at which a complete and valid message starts.
    fn find_message(&self, mut range: Range<usize>) -> Option<usize> {
        range.find(|&start| {
            let bytes = &self.buffer[start..];
            bytes[0] == STX && matches!(decode_at_start(bytes), Some((_, Ok(_))))
        })
    }

    /// Tells that nothing was received for a while, so that the next byte starts a new message.
    pub const fn line_was_quiet(&mut self) {
        self.is_disturbed = false;
    }

    /// Removes the first byte and everything else in front of the next possible message.
    fn discard_until_start(&mut self) {
        let start = self.buffer.iter().skip(1).position(|&byte| byte == STX);
        self.buffer
            .drain(..start.map_or(self.buffer.len(), |start| start + 1));
        self.is_disturbed = true;
    }
}

/// Decodes the message at the start of the bytes, and returns its total length as well.
fn decode_at_start(bytes: &[u8]) -> Option<(usize, Result<Frame, DecoderError>)> {
    let &[_, command, length] = bytes.first_chunk::<HEADER_LENGTH>()?;
    let parameters_end = HEADER_LENGTH + usize::from(length);
    let &[crc1, crc0, end] = bytes[HEADER_LENGTH..]
        .get(usize::from(length)..)?
        .first_chunk::<TRAILER_LENGTH>()?;

    let expected = crc(&bytes[1..parameters_end]);
    let found = u16::from_be_bytes([crc1, crc0]);
    let result = if end != ETX {
        Err(DecoderError::InvalidEndByte(end))
    } else if expected != found {
        Err(DecoderError::InvalidChecksum { expected, found })
    } else {
        Ok(Frame {
            command,
            parameters: bytes[HEADER_LENGTH..parameters_end].to_vec(),
        })
    };
    Some((parameters_end + TRAILER_LENGTH, result))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(command: u8, parameters: &[u8]) -> Vec<u8> {
        encode(command, parameters)[2..].to_vec()
    }

    fn frame(command: u8, parameters: &[u8]) -> Received<Frame> {
        Received::Message(Frame {
            command,
            parameters: parameters.to_vec(),
        })
    }

    #[test]
    fn encodes_with_startup_sequence() {
        assert_eq!(
            encode(0x83, &[0x74, 0x01]),
            [0xff, 0x02, 0x02, 0x83, 0x02, 0x74, 0x01, 0x04, 0x14, 0x03]
        );
    }

    fn decoder(bytes: &[&[u8]]) -> Decoder {
        Decoder {
            buffer: bytes.concat(),
            is_disturbed: false,
        }
    }

    #[test]
    fn decodes_byte_by_byte() {
        let mut decoder = Decoder::default();
        let bytes = message(0xe7, &[0, 31, 0, 1, 2, 3]);
        let (last, rest) = bytes.split_last().unwrap();
        for byte in rest {
            decoder.buffer.push(*byte);
            assert_eq!(decoder.next(), None);
        }
        decoder.buffer.push(*last);
        assert_eq!(decoder.next(), Some(Ok(frame(0xe7, &[0, 31, 0, 1, 2, 3]))));
        assert_eq!(decoder.buffer, []);
    }

    #[test]
    fn skips_noise_and_repeated_start_bytes() {
        let mut decoder = decoder(&[
            &[WAKEUP, 0x00, STX, 0x41, STX, STX],
            &message(0xf0, &[0, 1, 0x4d]),
        ]);
        assert_eq!(decoder.next(), Some(Ok(frame(0xf0, &[0, 1, 0x4d]))));
        assert_eq!(decoder.next(), None);
    }

    #[test]
    fn nak_is_reported_once() {
        let mut decoder = decoder(&[&[WAKEUP, NAK], &message(0xf0, &[NAK, STX, ETX]), &[NAK]]);
        assert_eq!(decoder.next(), Some(Ok(Received::Nak)));
        assert_eq!(decoder.next(), Some(Ok(frame(0xf0, &[NAK, STX, ETX]))));
        assert_eq!(decoder.next(), Some(Ok(Received::Nak)));
        assert_eq!(decoder.next(), None);
    }

    #[test]
    fn nak_is_not_searched_in_noise() {
        let mut decoder = decoder(&[&[0x00, NAK, STX, 0x01, NAK]]);
        assert_eq!(decoder.next(), None);
        decoder.buffer.push(NAK);
        assert_eq!(decoder.next(), None);

        decoder.line_was_quiet();
        decoder.buffer.push(NAK);
        assert_eq!(decoder.next(), Some(Ok(Received::Nak)));
    }

    #[test]
    fn continues_after_invalid_checksum() {
        let mut corrupted = message(0xf0, &[0, 1, 0x4d]);
        corrupted[4] ^= 1;
        let mut decoder = decoder(&[&corrupted, &message(0xf0, &[0, 1, 0x4d])]);
        assert!(matches!(
            decoder.next(),
            Some(Err(DecoderError::InvalidChecksum { .. }))
        ));
        assert_eq!(decoder.next(), Some(Ok(frame(0xf0, &[0, 1, 0x4d]))));
    }

    #[test]
    fn finds_message_after_noise_with_plausible_length() {
        let card_inserted = message(0xe8, &[0, 31, 0x0f, 0x81, 0xc2, 0x91]);
        let mut decoder = decoder(&[&[STX, 0xe8, 0x09], &card_inserted]);
        assert!(matches!(
            decoder.next(),
            Some(Err(DecoderError::InvalidChecksum { .. }))
        ));
        assert_eq!(
            decoder.next(),
            Some(Ok(frame(0xe8, &[0, 31, 0x0f, 0x81, 0xc2, 0x91])))
        );
    }

    #[test]
    fn continues_after_lost_byte() {
        let mut shortened = message(0xe7, &[0, 31, 0, NAK, 0, 0]);
        shortened.remove(3);
        let mut decoder = decoder(&[&shortened, &message(0xf0, &[0, 1, 0x4d])]);
        assert_eq!(decoder.next(), Some(Err(DecoderError::InvalidEndByte(STX))));
        assert_eq!(decoder.next(), Some(Ok(frame(0xf0, &[0, 1, 0x4d]))));
    }

    #[test]
    fn only_complete_messages_survive_a_pause() {
        let noise = [STX, 0xef, 0xff, STX, 0x90, 0xf0];
        let mut with_message = decoder(&[&noise, &message(0xf0, &[0, 1, 0x4d])]);
        assert_eq!(with_message.next(), None);
        with_message.discard_incomplete();
        assert_eq!(with_message.next(), Some(Ok(frame(0xf0, &[0, 1, 0x4d]))));

        let mut only_noise = decoder(&[&noise]);
        only_noise.discard_incomplete();
        assert_eq!(only_noise.buffer, []);
    }
}
