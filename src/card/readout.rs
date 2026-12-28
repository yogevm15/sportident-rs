use std::collections::BTreeSet;

use crate::card::memory::{CardContent, CardMemory};
use crate::card::punch::decode_half_day_time;
use crate::card::{CardType, Punch, StartOrFinishPunch, SubSecondPunch};
use crate::protocol::{Block, BLOCK_SIZE};

/// The punches stored on a card.
#[derive(Debug, PartialEq, Eq, Ord, PartialOrd, Clone)]
pub struct CardReadout {
    /// The number which is printed on the card.
    pub card_number: u32,
    /// The model of the card.
    pub card_type: CardType,
    /// The punch at the start.
    pub start: Option<StartOrFinishPunch>,
    /// The punch at the finish.
    pub finish: Option<StartOrFinishPunch>,
    /// The punch at the check station, or the clear station if that was the last one.
    ///
    /// It is never available on an SI-Card5, which might store fractions of a second in its place.
    pub check: Option<Punch>,
    /// The punches at the controls, in the order in which they were made.
    pub punches: Vec<Punch>,
}

impl CardContent for CardReadout {
    fn required_blocks(card_type: CardType, first_block: &Block) -> BTreeSet<u8> {
        let Some(layout) = Layout::new(card_type) else {
            // An SI-Card5 has only a single block.
            return BTreeSet::new();
        };

        (0..layout.punch_count(first_block))
            .map(|index| layout.punch_offset(index) / BLOCK_SIZE)
            .filter_map(|block| u8::try_from(block).ok())
            .collect()
    }

    fn decode(memory: &CardMemory) -> Self {
        Layout::new(memory.card.card_type)
            .map_or_else(|| decode_si5(memory), |layout| layout.decode(memory))
    }
}

/// Where a card, except for the SI-Card5, stores its data.
struct Layout {
    start: usize,
    finish: usize,
    check: usize,
    punch_count: usize,
    max_punches: usize,
    punches: Punches,
}

enum Punches {
    /// All punches follow each other, starting at this offset.
    At(usize),
    /// Each block contains 32 punches, but the blocks are not in order.
    Si6,
}

impl Layout {
    const fn new(card_type: CardType) -> Option<Self> {
        let (first_punch, max_punches) = match card_type {
            CardType::Si5 | CardType::TCard | CardType::FCard => return None,
            // The station might be configured to treat any SI-Card6 like an SI-Card6*, so the
            // difference can't be told by the card's number.
            CardType::Si6 | CardType::Si6Star => {
                return Some(Self {
                    start: 24,
                    finish: 20,
                    check: 28,
                    punch_count: 18,
                    max_punches: 192,
                    punches: Punches::Si6,
                })
            }
            CardType::Si8 => (136, 30),
            CardType::Si9 => (56, 50),
            CardType::PunchCard => (176, 20),
            CardType::Si10 | CardType::Si11 | CardType::Siac => (512, 128),
        };

        Some(Self {
            start: 12,
            finish: 16,
            check: 8,
            punch_count: 22,
            max_punches,
            punches: Punches::At(first_punch),
        })
    }

    /// The number of punches. Everything that is stored after them is outdated.
    fn punch_count(&self, first_block: &[u8]) -> usize {
        usize::from(first_block[self.punch_count]).min(self.max_punches)
    }

    const fn punch_offset(&self, index: usize) -> usize {
        const PUNCH_SIZE: usize = 4;
        const PUNCHES_PER_BLOCK: usize = BLOCK_SIZE / PUNCH_SIZE;
        const SI6_BLOCKS: [usize; 6] = [6, 7, 2, 3, 4, 5];

        match self.punches {
            Punches::At(offset) => offset + index * PUNCH_SIZE,
            Punches::Si6 => {
                SI6_BLOCKS[index / PUNCHES_PER_BLOCK] * BLOCK_SIZE
                    + index % PUNCHES_PER_BLOCK * PUNCH_SIZE
            }
        }
    }

    fn decode(&self, memory: &CardMemory) -> CardReadout {
        CardReadout {
            card_number: memory.card.number,
            card_type: memory.card.card_type,
            start: StartOrFinishPunch::decode(memory.array(self.start)),
            finish: StartOrFinishPunch::decode(memory.array(self.finish)),
            check: Punch::decode(memory.array(self.check)),
            punches: (0..self.punch_count(memory.bytes()))
                .filter_map(|index| Punch::decode(memory.array(self.punch_offset(index))))
                .collect(),
        }
    }
}

fn decode_si5(memory: &CardMemory) -> CardReadout {
    const START: usize = 19;
    const FINISH: usize = 21;
    const NEXT_PUNCH: usize = 23;
    /// The punches are stored in rows of 16 bytes: an untimed punch, followed by five timed ones.
    const ROWS: usize = 32;
    const ROW_SIZE: usize = 16;
    const TIMED_PUNCHES_PER_ROW: usize = 5;
    const MAX_TIMED_PUNCHES: usize = 30;
    const MAX_UNTIMED_PUNCHES: usize = 6;

    let start_or_finish = |offset| {
        decode_half_day_time(memory.array(offset)).map(|time| {
            StartOrFinishPunch::SubSecond(SubSecondPunch {
                time,
                day_of_week: None,
                week_counter: None,
            })
        })
    };

    // The card stores the number of the next punch, starting at one.
    let punch_count = usize::from(memory.bytes()[NEXT_PUNCH])
        .saturating_sub(1)
        .min(MAX_TIMED_PUNCHES + MAX_UNTIMED_PUNCHES);

    CardReadout {
        card_number: memory.card.number,
        card_type: memory.card.card_type,
        start: start_or_finish(START),
        finish: start_or_finish(FINISH),
        check: None,
        punches: (0..punch_count)
            .filter_map(|index| {
                if let Some(row) = index.checked_sub(MAX_TIMED_PUNCHES) {
                    let [code] = memory.array(ROWS + row * ROW_SIZE);
                    return Some(Punch::untimed(code));
                }
                let row = ROWS + index / TIMED_PUNCHES_PER_ROW * ROW_SIZE;
                Punch::decode_si5(memory.array(row + 1 + index % TIMED_PUNCHES_PER_ROW * 3))
            })
            .collect(),
    }
}
