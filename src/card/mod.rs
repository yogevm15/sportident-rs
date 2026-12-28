//! The cards and the structure of the data they contain, as described in
//! `SI_cards_data_structure_developer.ods`.

mod memory;
mod owner_data;
mod punch;
mod readout;

pub use memory::{CardContent, CardMemory};
pub use owner_data::CardOwnerData;
pub use punch::{CardPunch, DayOfWeek, Punch, StartOrFinishPunch, SubSecondPunch, WeekCounter};
pub use readout::CardReadout;

use crate::error::DecoderError;

/// The model of a card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Ord, PartialOrd, Hash)]
#[non_exhaustive]
pub enum CardType {
    /// SI-Card5, which stores up to 36 punches, the last 6 of them without a time.
    Si5,
    /// SI-Card6, which stores up to 64 punches.
    Si6,
    /// SI-Card6*, which stores up to 192 punches.
    Si6Star,
    /// SI-Card8, which stores up to 30 punches.
    Si8,
    /// SI-Card9, which stores up to 50 punches.
    Si9,
    /// SI-Card10, which stores up to 128 punches.
    Si10,
    /// SI-Card11, which stores up to 128 punches.
    Si11,
    /// SPORTident ActiveCard, which stores up to 128 punches.
    Siac,
    /// pCard, which stores up to 20 punches.
    PunchCard,
    /// tCard. It can be recognized, but not be read.
    TCard,
    /// fCard. It can be recognized, but not be read.
    FCard,
}

impl CardType {
    const fn new(number: u32) -> Result<Self, DecoderError> {
        Ok(match number {
            1..=499_999 => Self::Si5,
            500_000..=999_999 => Self::Si6,
            1_000_000..=1_999_999 => Self::Si9,
            2_000_000..=2_999_999 => Self::Si8,
            4_000_000..=4_999_999 => Self::PunchCard,
            6_000_000..=6_999_999 => Self::TCard,
            7_000_000..=7_999_999 => Self::Si10,
            8_000_000..=8_999_999 => Self::Siac,
            9_000_000..=9_999_999 => Self::Si11,
            14_000_000..=14_999_999 => Self::FCard,
            FIRST_SI6_STAR_NUMBER..=16_777_215 => Self::Si6Star,
            _ => return Err(DecoderError::InvalidCardNumber(number)),
        })
    }

    /// Whether this crate knows how the data on the card is structured.
    pub(crate) const fn is_readable(self) -> bool {
        !matches!(self, Self::TCard | Self::FCard)
    }
}

const FIRST_SI6_STAR_NUMBER: u32 = 16_711_680;

/// The identity of a card.
#[derive(Debug, PartialEq, Eq, Ord, PartialOrd, Clone, Copy, Hash)]
pub struct Card {
    /// The model of the card.
    pub card_type: CardType,
    /// The number which is printed on the card.
    pub number: u32,
}

impl Card {
    /// Determines the model of a card by its number.
    pub const fn new(number: u32) -> Result<Self, DecoderError> {
        match CardType::new(number) {
            Ok(card_type) => Ok(Self { card_type, number }),
            Err(error) => Err(error),
        }
    }

    /// Decodes a number as it is transmitted by the station.
    pub(crate) const fn from_si_number(si_number: u32) -> Result<Self, DecoderError> {
        const FIRST_BINARY_NUMBER: u32 = 500_000;

        // The most significant byte is the card series, which already follows from the number.
        let number = si_number & 0x00ff_ffff;
        if number >= FIRST_BINARY_NUMBER {
            return Self::new(number);
        }

        // The number of an SI-Card5 is printed as the series, followed by five digits.
        let (series, short_number) = (number >> 16, number & 0xffff);
        match series {
            0 | 1 => Self::new(short_number),
            2..=4 => Self::new(series * 100_000 + short_number),
            _ => Err(DecoderError::InvalidCardNumber(number)),
        }
    }

    /// Whether a number, as it is transmitted by the station, belongs to this card.
    pub(crate) fn has_si_number(self, si_number: u32) -> bool {
        self == Self::from_si6_number(si_number) || Self::from_si_number(si_number) == Ok(self)
    }

    /// Decodes the number of a card which the station identified as an SI-Card6.
    pub(crate) const fn from_si6_number(si_number: u32) -> Self {
        let number = si_number & 0x00ff_ffff;
        Self {
            card_type: if number >= FIRST_SI6_STAR_NUMBER {
                CardType::Si6Star
            } else {
                CardType::Si6
            },
            number,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbering_system() {
        // Copied from the "number system" sheet.
        for (si_number, number, card_type) in [
            (0x00_00_00_01, 1, CardType::Si5),
            (0x00_01_00_01, 1, CardType::Si5),
            (0x00_01_fd_e8, 65_000, CardType::Si5),
            (0x00_02_00_01, 200_001, CardType::Si5),
            (0x00_03_fd_e8, 365_000, CardType::Si5),
            (0x00_04_fd_e8, 465_000, CardType::Si5),
            (0x00_07_a1_21, 500_001, CardType::Si6),
            (0x00_0f_42_3f, 999_999, CardType::Si6),
            (0x01_0f_42_40, 1_000_000, CardType::Si9),
            (0x02_1e_84_80, 2_000_000, CardType::Si8),
            (0x04_3d_09_00, 4_000_000, CardType::PunchCard),
            (0x06_5b_8d_80, 6_000_000, CardType::TCard),
            (0x0e_d5_9f_80, 14_000_000, CardType::FCard),
            (0x0f_6a_cf_c0, 7_000_000, CardType::Si10),
            (0x0f_7a_12_00, 8_000_000, CardType::Siac),
            (0x0f_98_96_7f, 9_999_999, CardType::Si11),
            (0x00_ff_00_00, 16_711_680, CardType::Si6Star),
        ] {
            assert_eq!(
                Card::from_si_number(si_number),
                Ok(Card { card_type, number }),
                "{si_number:#010x}"
            );
        }
    }

    #[test]
    fn invalid_numbers() {
        for si_number in [0, 0x00_05_00_01, 0x00_07_00_01, 0x00_30_00_00] {
            assert!(Card::from_si_number(si_number).is_err(), "{si_number:#x}");
        }
    }
}
