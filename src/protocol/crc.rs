const POLYNOMIAL: u16 = 0x8005;

/// The CRC that protects all messages, equivalent to `crc529.c` from the PC programmer's guide.
///
/// The first two bytes are the initial register value. The remaining data is padded with zeros to a
/// whole number of 16-bit words, using a full word of padding if it already is one.
pub fn crc(data: &[u8]) -> u16 {
    let Some((&[high, low], rest)) = data.split_first_chunk::<2>() else {
        return 0;
    };
    let initial = u16::from_be_bytes([high, low]);
    if rest.is_empty() {
        return initial;
    }

    let padding = 2 - rest.len() % 2;
    rest.iter()
        .copied()
        .chain(std::iter::repeat_n(0, padding))
        .fold(initial, |register, byte| {
            (0..8).rev().fold(register, |register, bit| {
                let shifted = register << 1 | u16::from(byte >> bit & 1);
                if register & 0x8000 == 0 {
                    shifted
                } else {
                    shifted ^ POLYNOMIAL
                }
            })
        })
}

#[cfg(test)]
mod tests {
    use super::crc;

    #[test]
    fn matches_the_examples_of_the_programmers_guide() {
        // Chapter 2.3, get protocol configuration.
        assert_eq!(crc(&[0x83, 0x02, 0x74, 0x01]), 0x0414);
        // Chapter 3.1, get backup memory pointer.
        assert_eq!(crc(&[0x83, 0x02, 0x1c, 0x07]), 0x7406);
    }

    #[test]
    fn matches_the_reference_implementation() {
        // Computed by crc529.c, with an odd and an even length.
        assert_eq!(crc(&[0xf0, 0x01, 0x4d]), 0x6d0a);
        assert_eq!(crc(&[0x0f, 0xf0, 0x55, 0xaa, 0x01, 0x80]), 0x8b9c);
    }

    #[test]
    fn short_data() {
        assert_eq!(crc(&[]), 0);
        assert_eq!(crc(&[0x12]), 0);
        assert_eq!(crc(&[0x12, 0x34]), 0x1234);
    }
}
