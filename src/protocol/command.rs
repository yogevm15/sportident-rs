use crate::card::CardType;
use crate::protocol::frame;

const SET_MASTER_SLAVE: u8 = 0xf0;
const GET_SYSTEM_VALUE: u8 = 0x83;
const GET_SI5: u8 = 0xb1;
const GET_SI6_BLOCK: u8 = 0xe1;
const GET_SI8_BLOCK: u8 = 0xef;

const MASTER: u8 = 0x4d;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    /// Talk to the connected station itself, not to a station that is coupled to it.
    SetMasterMode,
    GetSystemConfiguration,
    ReadCardBlock {
        card_type: CardType,
        number: u8,
    },
}

impl Command {
    pub fn encode(self) -> Vec<u8> {
        match self {
            Self::SetMasterMode => frame::encode(SET_MASTER_SLAVE, &[MASTER]),
            // The start address and the number of bytes.
            Self::GetSystemConfiguration => frame::encode(GET_SYSTEM_VALUE, &[0x00, 0x80]),
            Self::ReadCardBlock { card_type, number } => match card_type {
                // It has only a single block.
                CardType::Si5 => frame::encode(GET_SI5, &[]),
                CardType::Si6 | CardType::Si6Star => frame::encode(GET_SI6_BLOCK, &[number]),
                _ => frame::encode(GET_SI8_BLOCK, &[number]),
            },
        }
    }
}
