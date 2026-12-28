//! Reads the memory of cards through a simulated station.

mod common;

use chrono::NaiveTime;
use common::{format_owner_data, format_readout, Fixture, Station, BLOCK_SIZE};
use sportident::{CardOwnerData, CardType, StartOrFinishPunch};

const EMPTY: u8 = 0xee;

/// The memory of real cards. The contact details of their owners were replaced.
macro_rules! fixtures {
    ($($card:ident: $number:literal { readouts: [$($readout:ident)*], owners: [$($owner:ident $blocks:tt)*] })*) => {
        $(mod $card {
            $(#[tokio::test(start_paused = true)]
            async fn $readout() {
                let text = include_str!(concat!("fixtures/", stringify!($card), "/", stringify!($readout), ".txt"));
                super::check_readout($number, text).await;
            })*

            $(#[tokio::test(start_paused = true)]
            async fn $owner() {
                let text = include_str!(concat!("fixtures/", stringify!($card), "/", stringify!($owner), ".txt"));
                super::check_owner_data($number, &$blocks, text).await;
            })*
        })*
    };
}

fixtures! {
    si8: 0x021f_9b2a {
        readouts: [empty full half_full only_finish only_start start_finish sub_second],
        owners: [empty_owner_data [0] normal_owner_data [0] full_owner_data [0]]
    }
    si10: 0x0f6b_e404 {
        readouts: [empty full half_full only_finish only_start start_finish sub_second],
        owners: [empty_owner_data [0] normal_owner_data [0] full_owner_data [0, 1]]
    }
    siac: 0x0f81_c291 {
        readouts: [empty full half_full only_finish only_start start_finish sub_second],
        owners: [empty_owner_data [0] normal_owner_data [0] full_owner_data [0, 1]]
    }
    pcard: 0x0446_cc05 {
        readouts: [empty full half_full only_finish only_start start_finish],
        owners: []
    }
    // The other pCard.
    pcard2: 0x0446_cc03 {
        readouts: [sub_second],
        owners: [empty_owner_data [0] normal_owner_data [0] full_owner_data [0, 1]]
    }
}

async fn check_readout(number: u32, fixture: &str) {
    let fixture = Fixture::parse(fixture);
    let (mut reader, mut station) = Station::readout().await;

    let (readout, _) = tokio::join!(
        reader.poll_card(),
        station.serve(0xe8, number, &fixture.memory)
    );

    assert_eq!(format_readout(&readout.unwrap()), fixture.expected);
}

async fn check_owner_data(number: u32, blocks: &[u8], fixture: &str) {
    let fixture = Fixture::parse(fixture);
    let (mut reader, mut station) = Station::readout().await;

    let (owner, requests) = tokio::join!(
        reader.poll_owner_data(),
        station.serve(0xe8, number, &fixture.memory)
    );

    assert_eq!(format_owner_data(&owner.unwrap()), fixture.expected);
    assert_eq!(requests, blocks);
}

fn time(time: &str) -> Option<NaiveTime> {
    Some(time.parse().unwrap())
}

/// Writes data into the memory of an otherwise empty card.
fn memory(contents: &[(usize, &[u8])]) -> Vec<u8> {
    let mut memory = vec![EMPTY; 8 * BLOCK_SIZE];
    for &(offset, data) in contents {
        memory[offset..offset + data.len()].copy_from_slice(data);
    }
    memory
}

#[tokio::test(start_paused = true)]
async fn only_necessary_blocks_are_read() {
    for (fixture, blocks) in [
        (include_str!("fixtures/siac/empty.txt"), &[0][..]),
        (include_str!("fixtures/siac/half_full.txt"), &[0, 4, 5]),
        (include_str!("fixtures/siac/full.txt"), &[0, 4, 5, 6, 7]),
    ] {
        let fixture = Fixture::parse(fixture);
        let (mut reader, mut station) = Station::readout().await;

        let (readout, requests) = tokio::join!(
            reader.poll_card(),
            station.serve(0xe8, 0x0f81_c291, &fixture.memory)
        );

        readout.unwrap();
        assert_eq!(requests, blocks);
    }
}

#[tokio::test(start_paused = true)]
async fn readout_with_owner_data() {
    let fixture = Fixture::parse(include_str!("fixtures/pcard/full.txt"));
    let (mut reader, mut station) = Station::readout().await;

    let (result, requests) = tokio::join!(
        reader.poll_card_with_owner_data(),
        station.serve(0xe8, 0x0446_cc05, &fixture.memory)
    );

    let (readout, owner) = result.unwrap();
    assert_eq!(format_readout(&readout), fixture.expected);
    assert_eq!(owner.first_name, "4639749");
    assert_eq!(owner.last_name, "Israel Orienteering Association");
    assert_eq!(owner.city.as_deref(), Some("Hakfar Hayarok"));
    assert_eq!(owner.zip.as_deref(), Some("4780000"));
    assert_eq!(owner.country.as_deref(), Some("ISR"));
    assert_eq!(requests, [0, 1]);
}

#[tokio::test(start_paused = true)]
async fn si9() {
    // 19 punches, so that the last one is in the second block.
    let punches: Vec<u8> = (0..19).flat_map(|i| [0x0a, 31 + i, 0x01, i]).collect();
    let memory = memory(&[
        (8, &[0x0b, 1, 0x00, 0x3c]),
        (22, &[19]),
        (24, &[0x01, 0x12, 0xd6, 0x87]),
        (32, b"Jane;Doe;"),
        (56, &punches),
    ]);
    let (mut reader, mut station) = Station::readout().await;

    let (result, requests) = tokio::join!(
        reader.poll_card_with_owner_data(),
        station.serve(0xe8, 0x0112_d687, &memory)
    );

    let (readout, owner) = result.unwrap();
    assert_eq!(readout.card_type, CardType::Si9);
    assert_eq!(readout.card_number, 1_234_567);
    assert_eq!(readout.punches.len(), 19);
    assert_eq!(readout.punches[18].code, 49);
    assert_eq!(readout.punches[18].time, time("00:04:34"));
    assert_eq!(owner.first_name, "Jane");
    assert_eq!(owner.last_name, "Doe");
    assert_eq!(requests, [0, 1]);
}

#[tokio::test(start_paused = true)]
async fn si5() {
    // 32 punches: 30 with a time and 2 without.
    let mut memory = memory(&[
        // The card number is 2/12345.
        (4, &[0x30, 0x39, 2]),
        (19, &[0x00, 0x3c]),
        (21, &[0x0e, 0x10]),
        (23, &[33]),
        (30, &[0x00, 0x07]),
        (0x20, &[131]),
        (0x30, &[132]),
    ]);
    for index in 0..30_u8 {
        let offset = 0x21 + usize::from(index / 5) * 16 + usize::from(index % 5) * 3;
        memory[offset..offset + 3].copy_from_slice(&[101 + index, 0x01, index]);
    }
    let (mut reader, mut station) = Station::readout().await;

    let (result, requests) = tokio::join!(
        reader.poll_card_with_owner_data(),
        station.serve(0xe5, 0x0002_3039, &memory)
    );

    let (readout, owner) = result.unwrap();
    assert_eq!(readout.card_type, CardType::Si5);
    assert_eq!(readout.card_number, 212_345);
    let start = readout.start.unwrap();
    assert_eq!(start.time(), time("00:01:00"));
    assert_eq!(start.day_of_week(), None);
    assert_eq!(start.code(), None);
    assert_eq!(readout.finish.unwrap().time(), time("01:00:00"));
    assert_eq!(readout.check, None);
    let codes: Vec<u16> = readout.punches.iter().map(|punch| punch.code).collect();
    assert_eq!(codes, Vec::from_iter(101..=132));
    assert_eq!(readout.punches[29].time, time("00:04:45"));
    assert_eq!(readout.punches[30].time, None);
    assert_eq!(owner, CardOwnerData::default());
    assert_eq!(requests, [0]);
}

#[tokio::test(start_paused = true)]
async fn si6() {
    let punch = |code| [0x0b, code, 0x00, code];
    let first_punches: Vec<u8> = (1..=32).flat_map(punch).collect();
    let memory = memory(&[
        (8, &[0x55, 0xaa, 0x00, 0x07, 0xa1, 0x21]),
        (16, &[0, 33, 33, 34]),
        (20, &[0x0b, 3, 0x00, 0x03]),
        (24, &[0x0b, 1, 0x00, 0x01]),
        (28, &[0x0b, 2, 0x00, 0x02]),
        (48, b"Doe                 "),
        (68, b"Jane                "),
        (88, b"SWE "),
        (92, b"Some Orienteering Club              "),
        (144, b"+100000000000"),
        (160, b"jane.doe@example.org"),
        (196, b"Main Street 1"),
        (216, b"Some City"),
        (232, b"12345"),
        (240, b"f"),
        (244, b"19721112"),
        (6 * BLOCK_SIZE, &first_punches),
        (7 * BLOCK_SIZE, &punch(33)),
    ]);
    let (mut reader, mut station) = Station::readout().await;

    let (result, requests) = tokio::join!(
        reader.poll_card_with_owner_data(),
        station.serve(0xe6, 0x0007_a121, &memory)
    );

    let (readout, owner) = result.unwrap();
    assert_eq!(readout.card_type, CardType::Si6);
    assert_eq!(readout.card_number, 500_001);
    assert_eq!(readout.start.unwrap().code(), Some(1));
    assert_eq!(readout.check.unwrap().code, 2);
    assert_eq!(readout.finish.unwrap().code(), Some(3));
    let codes: Vec<u16> = readout.punches.iter().map(|punch| punch.code).collect();
    assert_eq!(codes, Vec::from_iter(1..=33));
    assert_eq!(
        format_owner_data(&owner),
        "first_name: Jane\nlast_name: Doe\ngender: f\nbirthday: 19721112\n\
        club: Some Orienteering Club\nemail: jane.doe@example.org\nphone: +100000000000\n\
        city: Some City\nstreet: Main Street 1\nzip: 12345\ncountry: SWE\n"
    );
    assert_eq!(requests, [0, 1, 6, 7]);
}

#[tokio::test(start_paused = true)]
async fn si6_star() {
    // The blocks 6, 7, 2, 3, 4 and 5 contain the punches 1 to 192.
    let mut memory = memory(&[(10, &[0x00, 0xff, 0x00, 0x01]), (18, &[192])]);
    for (block, first_code) in [(6, 1), (7, 33), (2, 65), (3, 97), (4, 129), (5, 161_u8)] {
        for index in 0..32 {
            let offset = block * BLOCK_SIZE + usize::from(index) * 4;
            memory[offset..offset + 4].copy_from_slice(&[0, first_code + index, 0, 0]);
        }
    }
    let (mut reader, mut station) = Station::readout().await;

    let (readout, requests) = tokio::join!(
        reader.poll_card(),
        station.serve(0xe6, 0x00ff_0001, &memory)
    );

    let readout = readout.unwrap();
    assert_eq!(readout.card_type, CardType::Si6Star);
    let codes: Vec<u16> = readout.punches.iter().map(|punch| punch.code).collect();
    assert_eq!(codes, Vec::from_iter(1..=192));
    assert_eq!(requests, [0, 2, 3, 4, 5, 6, 7]);
}

#[tokio::test(start_paused = true)]
async fn invalid_punch_counts() {
    for (command, number, number_offset, count_offset, max_punches) in [
        (0xe5, 0x0000_0101, 4, 23, 36),
        (0xe6, 0x0007_a121, 11, 18, 192),
        (0xe8, 0x021f_9b2a, 25, 22, 30),
        (0xe8, 0x0112_d687, 25, 22, 50),
        (0xe8, 0x0446_cc05, 25, 22, 20),
        (0xe8, 0x0f6b_e404, 25, 22, 128),
        (0xe8, 0x0f81_c291, 25, 22, 128),
        (0xe8, 0x0f98_967f, 25, 22, 128),
    ] {
        // All bytes are valid as a part of a punch.
        let mut memory = vec![1; 8 * BLOCK_SIZE];
        let [_, high, middle, low] = u32::to_be_bytes(number);
        let number_bytes = if command == 0xe5 {
            [middle, low, high]
        } else {
            [high, middle, low]
        };
        memory[number_offset..number_offset + 3].copy_from_slice(&number_bytes);
        memory[count_offset] = 0xff;
        let (mut reader, mut station) = Station::readout().await;

        let (readout, _) =
            tokio::join!(reader.poll_card(), station.serve(command, number, &memory));

        let readout = readout.unwrap();
        assert_eq!(readout.punches.len(), max_punches, "{number:#x}");
    }
}

#[tokio::test(start_paused = true)]
async fn si5_without_punches() {
    for next_punch in [0, 1] {
        let memory = memory(&[(4, &[1, 1, 0]), (23, &[next_punch])]);
        let (mut reader, mut station) = Station::readout().await;

        let (readout, _) = tokio::join!(
            reader.poll_card(),
            station.serve(0xe5, 0x0000_0101, &memory)
        );

        let readout = readout.unwrap();
        assert_eq!(readout.punches, []);
        assert_eq!((readout.start, readout.finish), (None, None));
    }
}

#[tokio::test(start_paused = true)]
async fn start_and_finish_variants() {
    let memory = memory(&[
        (12, &[0x8a, 0x80, 0x00, 0x01]),
        (16, &[0x4a, 0x01, 0x00, 0x02]),
        (22, &[0]),
        (24, &[0x01, 0x12, 0xd6, 0x87]),
    ]);
    let (mut reader, mut station) = Station::readout().await;

    let (readout, _) = tokio::join!(
        reader.poll_card(),
        station.serve(0xe8, 0x0112_d687, &memory)
    );

    let readout = readout.unwrap();
    let start = readout.start.unwrap();
    assert!(matches!(start, StartOrFinishPunch::SubSecond(_)));
    assert_eq!(start.time(), time("00:00:01.500"));
    let finish = readout.finish.unwrap();
    assert!(matches!(finish, StartOrFinishPunch::Normal(_)));
    assert_eq!(finish.code(), Some(257));
}

#[tokio::test(start_paused = true)]
async fn invalid_times_do_not_prevent_reading_a_card() {
    let memory = memory(&[
        (8, &[0xff; 4]),
        (12, &[0; 4]),
        (16, &[0x02, 3, 0xf0, 0x00]),
        (22, &[4]),
        (24, &[0x01, 0x12, 0xd6, 0x87]),
        // The second one has an invalid time, and the third one has none.
        (
            56,
            &[0x02, 31, 0, 1, 0x02, 32, 0xf0, 0, 0x35, 110, 0xee, 0xee],
        ),
        (68, &[0x02, 33, 0, 9]),
    ]);
    let (mut reader, mut station) = Station::readout().await;

    let (readout, _) = tokio::join!(
        reader.poll_card(),
        station.serve(0xe8, 0x0112_d687, &memory)
    );

    let readout = readout.unwrap();
    assert_eq!((readout.check, readout.start), (None, None));
    let finish = readout.finish.unwrap();
    assert_eq!((finish.code(), finish.time()), (Some(3), None));
    let punches: Vec<_> = readout.punches.iter().map(|p| (p.code, p.time)).collect();
    assert_eq!(
        punches,
        [
            (31, time("00:00:01")),
            (32, None),
            (110, None),
            (33, time("00:00:09"))
        ]
    );
}
