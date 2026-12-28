use std::collections::BTreeSet;
use std::ops::Range;

use crate::card::memory::{CardContent, CardMemory};
use crate::card::CardType;
use crate::error::DecoderError;
use crate::protocol::Block;

/// The personal data of a card's owner.
///
/// SI-Card8 and SI-Card9 only contain the name, and SI-Card5 contains nothing at all.
#[derive(Debug, Default, PartialEq, Eq, Ord, PartialOrd, Clone)]
#[allow(missing_docs)]
pub struct CardOwnerData {
    pub first_name: String,
    pub last_name: String,
    pub gender: Option<String>,
    pub birthday: Option<String>,
    pub club: Option<String>,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub city: Option<String>,
    pub street: Option<String>,
    pub zip: Option<String>,
    pub country: Option<String>,
}

impl CardContent for CardOwnerData {
    fn required_blocks(card_type: CardType, _first_block: &Block) -> BTreeSet<u8> {
        match card_type {
            CardType::Si5 | CardType::Si9 | CardType::TCard | CardType::FCard => BTreeSet::new(),
            CardType::Si6
            | CardType::Si6Star
            | CardType::Si8
            | CardType::Si10
            | CardType::Si11
            | CardType::Siac
            | CardType::PunchCard => BTreeSet::from([1]),
        }
    }

    fn decode(memory: &CardMemory) -> Result<Self, DecoderError> {
        Ok(match memory.card.card_type {
            CardType::Si5 | CardType::TCard | CardType::FCard => Self::default(),
            CardType::Si6 | CardType::Si6Star => Self::from_fixed_fields(memory.bytes()),
            CardType::Si8 => Self::from_list(&memory.bytes()[32..136], 2),
            CardType::Si9 => Self::from_list(&memory.bytes()[32..56], 2),
            CardType::Si10 | CardType::Si11 | CardType::Siac | CardType::PunchCard => {
                Self::from_list(&memory.bytes()[32..160], 11)
            }
        })
    }
}

impl CardOwnerData {
    /// Decodes the first fields of a semicolon separated list. Missing fields are empty.
    fn from_list(data: &[u8], field_count: usize) -> Self {
        let mut remaining = Some(data);
        let mut fields = std::iter::from_fn(|| {
            let data = remaining?;
            let field = data.split(|&byte| byte == b';').next()?;
            let is_terminated = field.len() < data.len();
            let used = used_part(field, is_terminated);
            // Whatever follows after unused memory does not belong to the list.
            remaining = if used.len() == field.len() {
                data.get(field.len() + 1..)
            } else {
                None
            };
            Some(decode_text(used))
        })
        .take(field_count);
        let mut next = || fields.next().filter(|field| !field.is_empty());

        Self {
            first_name: next().unwrap_or_default(),
            last_name: next().unwrap_or_default(),
            gender: next(),
            birthday: next(),
            club: next(),
            email: next(),
            phone: next(),
            city: next(),
            street: next(),
            zip: next(),
            country: next(),
        }
    }

    /// Decodes the owner data of an SI-Card6, where each field has a fixed position.
    fn from_fixed_fields(data: &[u8]) -> Self {
        let field = |range: Range<usize>| {
            Some(decode_text(used_part(&data[range], false))).filter(|field| !field.is_empty())
        };

        Self {
            last_name: field(48..68).unwrap_or_default(),
            first_name: field(68..88).unwrap_or_default(),
            country: field(88..92),
            club: field(92..128),
            phone: field(144..160),
            email: field(160..196),
            street: field(196..216),
            city: field(216..232),
            zip: field(232..240),
            gender: field(240..244),
            birthday: field(244..252),
        }
    }
}

/// The part of a field in front of memory which was never written, or cleared.
fn used_part(field: &[u8], is_terminated: bool) -> &[u8] {
    // A single 0xee could be an "î", unless it fills up the end of the available memory.
    let end = (0..field.len()).find(|&index| {
        let rest = &field[index..];
        rest[0] == 0 || (rest == [0xee] && !is_terminated) || rest.starts_with(&[0xee, 0xee])
    });
    &field[..end.unwrap_or(field.len())]
}

/// Decodes UTF-8 or, as cards don't reliably tell their character set, ISO 8859-1.
fn decode_text(text: &[u8]) -> String {
    std::str::from_utf8(text)
        .map_or_else(
            |_| text.iter().copied().map(char::from).collect(),
            ToString::to_string,
        )
        .trim_matches(' ')
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(data: &[u8]) -> (String, String) {
        let owner = CardOwnerData::from_list(data, 2);
        (owner.first_name, owner.last_name)
    }

    fn pair(first: &str, last: &str) -> (String, String) {
        (first.to_string(), last.to_string())
    }

    #[test]
    fn never_written() {
        assert_eq!(
            CardOwnerData::from_list(&[0xee; 128], 11),
            CardOwnerData::default()
        );
        assert_eq!(
            CardOwnerData::from_list(&[0; 128], 11),
            CardOwnerData::default()
        );
    }

    #[test]
    fn missing_separators() {
        assert_eq!(names(b"Jane;Doe\xee\xee\xee"), pair("Jane", "Doe"));
        assert_eq!(names(b"Jane;Doe"), pair("Jane", "Doe"));
        assert_eq!(names(b"Jane\xee\xeeold;data;"), pair("Jane", ""));
    }

    #[test]
    fn character_sets() {
        assert_eq!(names("Jürgen;Müller;".as_bytes()), pair("Jürgen", "Müller"));
        assert_eq!(names(b"J\xfcrgen;M\xfcller;"), pair("Jürgen", "Müller"));
        assert_eq!(names(b"Beno\xeet;Ma\xeetre;"), pair("Benoît", "Maître"));
        assert_eq!(names(b"Test\xee;Doe\xee"), pair("Testî", "Doe"));
    }
}
