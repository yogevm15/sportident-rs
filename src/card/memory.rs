use std::collections::BTreeSet;

use crate::card::{Card, CardType};
use crate::error::{DecoderError, Error};
use crate::protocol::{Block, BLOCK_SIZE};

const MAX_BLOCKS: usize = 8;

/// Memory which was never written.
const EMPTY: u8 = 0xee;

/// Something that can be decoded from the memory of a card.
pub trait CardContent: Sized {
    /// The blocks that have to be read, depending on the first one, which is always available.
    fn required_blocks(card_type: CardType, first_block: &Block) -> BTreeSet<u8>;

    fn decode(memory: &CardMemory) -> Result<Self, DecoderError>;
}

impl<A: CardContent, B: CardContent> CardContent for (A, B) {
    fn required_blocks(card_type: CardType, first_block: &Block) -> BTreeSet<u8> {
        let mut blocks = A::required_blocks(card_type, first_block);
        blocks.extend(B::required_blocks(card_type, first_block));
        blocks
    }

    fn decode(memory: &CardMemory) -> Result<Self, DecoderError> {
        Ok((A::decode(memory)?, B::decode(memory)?))
    }
}

/// The memory of a card, as far as it has been read.
pub struct CardMemory {
    pub card: Card,
    data: Vec<u8>,
}

impl CardMemory {
    pub fn new(card: Card, first_block: &Block) -> Result<Self, Error> {
        let mut memory = Self {
            card,
            data: vec![EMPTY; MAX_BLOCKS * BLOCK_SIZE],
        };
        memory.insert(0, first_block);

        // The card might have been exchanged after the station announced it.
        if memory.card_number()? != card.number {
            return Err(Error::CardRemovedWhileReadingData);
        }

        Ok(memory)
    }

    pub fn insert(&mut self, number: u8, block: &Block) {
        let start = usize::from(number) * BLOCK_SIZE;
        self.data[start..start + BLOCK_SIZE].copy_from_slice(block);
    }

    pub fn bytes(&self) -> &[u8] {
        &self.data
    }

    pub fn array<const N: usize>(&self, offset: usize) -> [u8; N] {
        std::array::from_fn(|index| self.data[offset + index])
    }

    fn card_number(&self) -> Result<u32, Error> {
        Ok(match self.card.card_type {
            CardType::Si5 => {
                let [high, low, series] = self.array(4);
                Card::from_si_number(u32::from_be_bytes([0, series, high, low]))?.number
            }
            CardType::Si6 | CardType::Si6Star => {
                let [high, middle, low] = self.array(11);
                u32::from_be_bytes([0, high, middle, low])
            }
            CardType::Si8
            | CardType::Si9
            | CardType::Si10
            | CardType::Si11
            | CardType::Siac
            | CardType::PunchCard => {
                let [high, middle, low] = self.array(25);
                u32::from_be_bytes([0, high, middle, low])
            }
            CardType::TCard | CardType::FCard => return Err(Error::UnsupportedCard(self.card)),
        })
    }
}
