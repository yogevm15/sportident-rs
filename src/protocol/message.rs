use crate::card::{Card, CardPunch, SubSecondPunch};
use crate::error::DecoderError;
use crate::protocol::frame::Frame;
use crate::protocol::system_configuration::SystemConfiguration;
use crate::protocol::Block;

const MAX_STATION_CODE: u16 = 1023;
/// Marks the station code of a punch that a SIAC transmitted by radio. This is not documented.
const TRANSMITTED_BY_RADIO: u16 = 0x8000;

/// Something the station sent, either as a response to a command or on its own.
#[derive(Debug, PartialEq)]
pub enum Message {
    MasterSlaveModeSet,
    SystemConfiguration(Box<SystemConfiguration>),
    CardInserted(Card),
    /// The card's number is contained as it was transmitted, if at all.
    CardRemoved(Option<u32>),
    CardBlock {
        number: u8,
        data: Box<Block>,
    },
    Punch(CardPunch),
    /// A valid message which this crate has no use for.
    Unknown,
}

impl TryFrom<Frame> for Message {
    type Error = DecoderError;

    fn try_from(frame: Frame) -> Result<Self, DecoderError> {
        let Frame {
            command,
            parameters,
        } = frame;
        let invalid_length = || DecoderError::InvalidMessageLength {
            command,
            length: parameters.len(),
        };

        // All messages start with the code number of the station.
        let (&station_code, data) = parameters
            .split_first_chunk::<2>()
            .ok_or_else(invalid_length)?;

        Ok(match command {
            // It confirms the mode. This is the wrong one, in which it forwards all commands.
            0xf0 if data == [0x53] => Self::Unknown,
            0xf0 => Self::MasterSlaveModeSet,
            0x83 => match data.split_first() {
                Some((0, data)) => Self::SystemConfiguration(Box::new(
                    SystemConfiguration::decode(data.try_into().map_err(|_| invalid_length())?),
                )),
                // Only a part of the configuration, which is never requested.
                _ => Self::Unknown,
            },
            0xe5 | 0xe6 | 0xe8 => {
                let number = u32::from_be_bytes(data.try_into().map_err(|_| invalid_length())?);
                Self::CardInserted(if command == 0xe6 {
                    Card::from_si6_number(number)
                } else {
                    Card::from_si_number(number)?
                })
            }
            0xe7 => Self::CardRemoved(data.first_chunk().copied().map(u32::from_be_bytes)),
            0xb1 => Self::CardBlock {
                number: 0,
                data: data.to_vec().try_into().map_err(|_| invalid_length())?,
            },
            0xe1 | 0xef => {
                let (&number, data) = data.split_first().ok_or_else(invalid_length)?;
                Self::CardBlock {
                    number,
                    data: data.to_vec().try_into().map_err(|_| invalid_length())?,
                }
            }
            0xd3 => {
                let &[sn3, sn2, sn1, sn0, td, th, tl, tss, mem2, mem1, mem0] =
                    data.first_chunk().ok_or_else(invalid_length)?;
                let station_code = u16::from_be_bytes(station_code);
                let number = u32::from_be_bytes([sn3, sn2, sn1, sn0]);
                Self::Punch(CardPunch {
                    station_code: station_code & MAX_STATION_CODE,
                    card: match number {
                        0 => None,
                        number => Some(Card::from_si_number(number)?),
                    },
                    punch: SubSecondPunch::decode([td, tss, th, tl]).ok_or_else(|| {
                        DecoderError::InvalidPunchTime(u16::from_be_bytes([th, tl]))
                    })?,
                    backup_address: (station_code & TRANSMITTED_BY_RADIO == 0)
                        .then_some(u32::from_be_bytes([0, mem2, mem1, mem0])),
                })
            }
            _ => Self::Unknown,
        })
    }
}
