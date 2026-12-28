//! The behavior of the reader when something unexpected happens on the line.

mod common;

use std::future::Future;
use std::time::Duration;

use common::{
    configuration, encode, message, Fixture, Station, ACK, AUTO_SEND, BEACON_READOUT, CONTROL,
    HANDSHAKE, NAK, READOUT,
};
use sportident::{DecoderError, Error, Model, Reader, StationMode};
use tokio::io::AsyncReadExt;
use tokio::time::timeout;

const SI8_NUMBER: u32 = 0x021f_9b2a;
const PCARD_NUMBER: u32 = 0x0446_cc05;

fn si8() -> Vec<u8> {
    Fixture::parse(include_str!("fixtures/si8/full.txt")).memory
}

fn pcard() -> Vec<u8> {
    Fixture::parse(include_str!("fixtures/pcard/full.txt")).memory
}

fn block(memory: &[u8], number: u8) -> Vec<u8> {
    let start = usize::from(number) * common::BLOCK_SIZE;
    [&[number], &memory[start..start + common::BLOCK_SIZE]].concat()
}

/// Asserts that the reader is still able to read a card.
async fn assert_usable(reader: &mut Reader<tokio::io::DuplexStream>, station: &mut Station) {
    let memory = pcard();
    let (readout, _) = tokio::join!(
        reader.poll_card(),
        station.serve(0xe8, PCARD_NUMBER, &memory)
    );
    assert_eq!(readout.unwrap().card_number, 4_639_749);
}

#[tokio::test(start_paused = true)]
async fn connects() {
    let (reader, _) = Station::readout().await;

    let configuration = reader.system_configuration();
    assert_eq!(configuration.model, Model::BSM7RS232);
    assert_eq!(configuration.mode, StationMode::Readout);
    assert_eq!(configuration.station_code, 31);
}

#[tokio::test(start_paused = true)]
async fn connecting_to_a_silent_station_fails() {
    let (host, _station) = tokio::io::duplex(4096);

    let error = Reader::from_stream(host).await.unwrap_err();

    assert!(matches!(error, Error::Timeout), "{error:?}");
}

#[tokio::test(start_paused = true)]
async fn connecting_to_a_closed_port_fails() {
    let (host, mut station) = tokio::io::duplex(4096);

    let (reader, ()) = tokio::join!(Reader::from_stream(host), async move {
        station.read_u8().await.unwrap();
    });

    let error = reader.unwrap_err();
    assert!(
        matches!(error, Error::PortClosed | Error::IoError(_)),
        "{error:?}"
    );
    assert!(!error.is_recoverable());
}

#[tokio::test(start_paused = true)]
async fn does_not_accept_the_wrong_mode() {
    let (host, stream) = tokio::io::duplex(4096);
    let mut station = Station { stream };

    let (reader, ()) = tokio::join!(Reader::from_stream(host), async {
        station.receive().await;
        station.send(0xf0, &[0x53]).await;
    });

    let error = reader.unwrap_err();
    assert!(matches!(error, Error::Timeout), "{error:?}");
}

#[tokio::test(start_paused = true)]
async fn connects_while_the_station_sends_other_messages() {
    let (host, stream) = tokio::io::duplex(4096);
    let mut station = Station { stream };

    let (reader, ()) = tokio::join!(Reader::from_stream(host), async {
        station.send(0xe7, &PCARD_NUMBER.to_be_bytes()).await;
        station.receive().await;
        station.send(0xf0, &[0x4d]).await;
        station.receive().await;
        station.send(0xe8, &PCARD_NUMBER.to_be_bytes()).await;
        let configuration = configuration(READOUT, HANDSHAKE);
        station.send(0x83, &configuration).await;
    });

    reader.unwrap();
}

#[tokio::test(start_paused = true)]
async fn wrong_modes() {
    let (mut reader, _station) = Station::connect(READOUT, 0b100).await;
    let error = reader.poll_card().await.unwrap_err();
    assert!(matches!(error, Error::NotExtendedProtocolMode), "{error:?}");
    let error = reader.poll_punch().await.unwrap_err();
    assert!(matches!(error, Error::NotExtendedProtocolMode), "{error:?}");

    let (mut reader, _station) = Station::connect(CONTROL, HANDSHAKE).await;
    let error = reader.poll_card().await.unwrap_err();
    assert!(matches!(error, Error::NotReadoutMode), "{error:?}");
    let error = reader.poll_punch().await.unwrap_err();
    assert!(matches!(error, Error::NotAutoSendMode), "{error:?}");

    let (mut reader, _station) = Station::connect(READOUT, AUTO_SEND).await;
    let error = reader.poll_card().await.unwrap_err();
    assert!(matches!(error, Error::NotHandshakeMode), "{error:?}");
    assert!(!error.is_recoverable());

    // This is a readout station as well.
    let (mut reader, mut station) = Station::connect(BEACON_READOUT, HANDSHAKE).await;
    assert_usable(&mut reader, &mut station).await;

    // It is not documented that this can't work.
    let (mut reader, mut station) = Station::connect(READOUT, 0b001).await;
    assert_usable(&mut reader, &mut station).await;
}

#[tokio::test(start_paused = true)]
async fn beep_acknowledges() {
    let (mut reader, mut station) = Station::readout().await;

    reader.beep_until_card_removed().await.unwrap();

    assert_eq!(station.stream.read_u8().await.unwrap(), ACK);
    station.expect_silence().await;
}

#[tokio::test(start_paused = true)]
async fn messages_arrive_in_pieces() {
    let (mut reader, mut station) = Station::readout().await;
    let memory = pcard();

    let (readout, ()) = tokio::join!(reader.poll_card(), async {
        for byte in message(0xe8, &PCARD_NUMBER.to_be_bytes()) {
            station.send_raw(&[byte]).await;
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        for number in 0..=1 {
            station.expect(0xef, &[number]).await;
            for bytes in message(0xef, &block(&memory, number)).chunks(3) {
                station.send_raw(bytes).await;
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        }
    });

    assert_eq!(readout.unwrap().punches.len(), 20);
}

#[tokio::test(start_paused = true)]
async fn card_removed_while_reading() {
    // The station either tells it, does not accept the commands, or both.
    let removed = message(0xe7, &SI8_NUMBER.to_be_bytes());
    for (response, requests) in [
        (removed.clone(), 1),
        (vec![NAK], 3),
        ([&removed[..], &[NAK]].concat(), 1),
        ([&[NAK], &removed[..]].concat(), 2),
    ] {
        let (mut reader, mut station) = Station::readout().await;
        let memory = si8();

        let (readout, ()) = tokio::join!(reader.poll_card(), async {
            station.send(0xe8, &SI8_NUMBER.to_be_bytes()).await;
            station.expect(0xef, &[0]).await;
            station.send(0xef, &block(&memory, 0)).await;
            for _ in 0..requests {
                station.expect(0xef, &[1]).await;
                station.send_raw(&response).await;
            }
        });

        let error = readout.unwrap_err();
        assert!(
            matches!(error, Error::CardRemovedWhileReadingData),
            "{error:?}"
        );
        assert!(error.is_recoverable());
        assert_usable(&mut reader, &mut station).await;
    }
}

#[tokio::test(start_paused = true)]
async fn next_card_inserted_while_reading() {
    let (mut reader, mut station) = Station::readout().await;

    let (readout, ()) = tokio::join!(reader.poll_card(), async {
        station.send(0xe8, &SI8_NUMBER.to_be_bytes()).await;
        station.expect(0xef, &[0]).await;
        station.send(0xe8, &PCARD_NUMBER.to_be_bytes()).await;
    });
    let error = readout.unwrap_err();
    assert!(
        matches!(error, Error::CardRemovedWhileReadingData),
        "{error:?}"
    );

    // The second card is read without being announced again.
    let memory = pcard();
    let (readout, ()) = tokio::join!(reader.poll_card(), async {
        for number in 0..=1 {
            station.expect(0xef, &[number]).await;
            station.send(0xef, &block(&memory, number)).await;
        }
    });
    assert_eq!(readout.unwrap().card_number, 4_639_749);

    // But only once.
    let (readout, ()) = tokio::join!(
        timeout(Duration::from_secs(61), reader.poll_card()),
        station.expect_silence()
    );
    readout.unwrap_err();
}

#[tokio::test(start_paused = true)]
async fn harmless_messages_while_reading() {
    let (mut reader, mut station) = Station::readout().await;
    let memory = pcard();

    let (readout, ()) = tokio::join!(reader.poll_card(), async {
        station.send(0xe8, &PCARD_NUMBER.to_be_bytes()).await;
        // The previous card was removed, and this one is announced again.
        station.expect(0xef, &[0]).await;
        station.send(0xe7, &SI8_NUMBER.to_be_bytes()).await;
        station.send(0xe8, &PCARD_NUMBER.to_be_bytes()).await;
        station.send(0xef, &block(&memory, 0)).await;
        // The station is busy once.
        station.expect(0xef, &[1]).await;
        station.send_raw(&[NAK]).await;
        station.expect(0xef, &[1]).await;
        station.send(0xef, &block(&memory, 1)).await;
    });

    assert_eq!(readout.unwrap().punches.len(), 20);
}

#[tokio::test(start_paused = true)]
async fn data_of_another_card_is_not_mixed_up() {
    let (mut reader, mut station) = Station::readout().await;

    let memory = pcard();
    let (readout, _) = tokio::join!(reader.poll_card(), station.serve(0xe8, SI8_NUMBER, &memory));

    let error = readout.unwrap_err();
    assert!(
        matches!(error, Error::CardRemovedWhileReadingData),
        "{error:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn disturbed_blocks_are_read_again() {
    let (mut reader, mut station) = Station::readout().await;
    let memory = pcard();

    let (readout, ()) = tokio::join!(reader.poll_card(), async {
        station.send(0xe8, &PCARD_NUMBER.to_be_bytes()).await;

        station.expect(0xef, &[0]).await;
        let mut corrupted = message(0xef, &block(&memory, 0));
        corrupted[50] ^= 0x10;
        station.send_raw(&corrupted).await;

        station.expect(0xef, &[0]).await;
        let mut shortened = message(0xef, &block(&memory, 0));
        shortened.remove(50);
        station.send_raw(&shortened).await;

        station.expect(0xef, &[0]).await;
        station.send(0xef, &block(&memory, 0)).await;

        // The first response arrives too late.
        station.expect(0xef, &[1]).await;
        station.expect(0xef, &[1]).await;
        station.send(0xef, &block(&memory, 0)).await;
        station.send(0xef, &block(&memory, 1)).await;
    });

    assert_eq!(readout.unwrap().punches.len(), 20);
}

/// The memory of a pCard, whose punches look like the starts of messages with the code 0x80 and above.
fn confusing_pcard() -> Vec<u8> {
    let mut memory = pcard();
    for (index, punch) in (0..).zip(memory[176..].chunks_mut(4)) {
        // Monday morning, contains NAK.
        punch.copy_from_slice(&[0x02, 0x80 + index, 0x15, 0x15]);
    }
    memory
}

#[tokio::test(start_paused = true)]
async fn a_single_transmission_error_is_harmless() {
    let memory = confusing_pcard();
    let intact = message(0xef, &block(&memory, 1));

    for position in 0..intact.len() {
        let mut removed = intact.clone();
        removed.remove(position);
        let mut inserted = intact.clone();
        inserted.insert(position, 0x02);
        let mut changed = intact.clone();
        changed[position] ^= 0x55;

        for response in [removed, inserted, changed] {
            let (mut reader, mut station) = Station::readout().await;
            let (readout, _) = tokio::join!(reader.poll_card(), async {
                station.send(0xe8, &PCARD_NUMBER.to_be_bytes()).await;
                station.expect(0xef, &[0]).await;
                station.send(0xef, &block(&memory, 0)).await;
                station.expect(0xef, &[1]).await;
                station.send_raw(&response).await;
                // If the start was doubled, the response is still valid.
                timeout(Duration::from_secs(5), async {
                    station.expect(0xef, &[1]).await;
                    station.send(0xef, &block(&memory, 1)).await;
                })
                .await
            });

            let readout = readout.unwrap_or_else(|error| panic!("{position}: {error:?}"));
            let codes: Vec<u16> = readout.punches.iter().map(|punch| punch.code).collect();
            assert_eq!(codes, Vec::from_iter(0x80..0x94), "{position}");
        }
    }
}

#[tokio::test(start_paused = true)]
async fn unresponsive_station_while_reading() {
    let (mut reader, mut station) = Station::readout().await;

    let (readout, ()) = tokio::join!(reader.poll_card(), async {
        station.send(0xe8, &PCARD_NUMBER.to_be_bytes()).await;
        for _ in 0..3 {
            station.expect(0xef, &[0]).await;
        }
    });

    let error = readout.unwrap_err();
    assert!(matches!(error, Error::Timeout), "{error:?}");
    assert!(error.is_recoverable());
    station.expect_silence().await;
    assert_usable(&mut reader, &mut station).await;
}

#[tokio::test(start_paused = true)]
async fn reports_and_recovers_from_garbage() {
    let (mut reader, mut station) = Station::readout().await;

    // This looks like the start of a long message.
    let (readout, ()) = tokio::join!(
        reader.poll_card(),
        station.send_raw(&[0x00, 0x02, 0xef, 0xff, 0x15])
    );
    let error = readout.unwrap_err();
    assert!(
        matches!(error, Error::DecoderError(DecoderError::IncompleteMessage)),
        "{error:?}"
    );
    assert!(error.is_recoverable());
    assert_usable(&mut reader, &mut station).await;

    let mut corrupted = message(0xe8, &SI8_NUMBER.to_be_bytes());
    corrupted[6] ^= 1;
    let (readout, ()) = tokio::join!(reader.poll_card(), station.send_raw(&corrupted));
    let error = readout.unwrap_err();
    assert!(
        matches!(
            error,
            Error::DecoderError(DecoderError::InvalidChecksum { .. })
        ),
        "{error:?}"
    );
    assert_usable(&mut reader, &mut station).await;
}

#[tokio::test(start_paused = true)]
async fn message_after_noise_is_not_lost() {
    let (mut reader, mut station) = Station::readout().await;

    station.send_raw(&[0x02, 0xef, 0xff]).await;
    station.send(0xe8, &PCARD_NUMBER.to_be_bytes()).await;
    let error = reader.poll_card().await.unwrap_err();
    assert!(
        matches!(error, Error::DecoderError(DecoderError::IncompleteMessage)),
        "{error:?}"
    );

    let memory = pcard();
    let (readout, ()) = tokio::join!(reader.poll_card(), async {
        for number in 0..=1 {
            station.expect(0xef, &[number]).await;
            station.send(0xef, &block(&memory, number)).await;
        }
    });
    readout.unwrap();
}

#[tokio::test(start_paused = true)]
async fn noise_is_discarded_even_when_polling_with_a_short_timeout() {
    let (mut reader, mut station) = Station::readout().await;

    station.send_raw(&[0x02, 0xef, 0xff]).await;
    let mut errors = 0;
    for _ in 0..10 {
        if let Ok(result) = timeout(Duration::from_millis(100), reader.poll_card()).await {
            result.unwrap_err();
            errors += 1;
        }
    }

    assert_eq!(errors, 1);
    assert_usable(&mut reader, &mut station).await;
}

#[tokio::test(start_paused = true)]
async fn unsupported_card() {
    let (mut reader, mut station) = Station::readout().await;

    // A tCard.
    let (readout, ()) = tokio::join!(
        reader.poll_card(),
        station.send(0xe8, &[0x06, 0x5b, 0x8d, 0x80])
    );

    let error = readout.unwrap_err();
    assert!(
        matches!(error, Error::UnsupportedCard(card) if card.number == 6_000_000),
        "{error:?}"
    );
    assert!(error.is_recoverable());
    assert_usable(&mut reader, &mut station).await;
}

#[tokio::test(start_paused = true)]
async fn waiting_for_a_card_can_be_cancelled() {
    let (mut reader, mut station) = Station::readout().await;
    let announcement = message(0xe8, &PCARD_NUMBER.to_be_bytes());
    let (first, second) = announcement.split_at(4);

    station.send_raw(first).await;
    timeout(Duration::from_millis(10), reader.poll_card())
        .await
        .unwrap_err();
    station.send_raw(second).await;

    let memory = pcard();
    let (readout, ()) = tokio::join!(reader.poll_card(), async {
        for number in 0..=1 {
            station.expect(0xef, &[number]).await;
            station.send(0xef, &block(&memory, number)).await;
        }
    });
    readout.unwrap();
}

#[tokio::test(start_paused = true)]
async fn receives_punches() {
    let (mut reader, mut station) = Station::connect(CONTROL, AUTO_SEND).await;

    station.send_raw(&[NAK]).await;
    let mut record = SI8_NUMBER.to_be_bytes().to_vec();
    // Sunday of the second week, 12:01:00.5
    record.extend([0b0001_0001, 0x00, 0x3c, 0x80, 0x00, 0x01, 0x08]);
    station.send(0xd3, &record).await;
    // A light beam does not have a card number.
    record[..4].fill(0);
    station.send(0xd3, &record).await;

    let punch = reader.poll_punch().await.unwrap();
    assert_eq!(punch.station_code, 31);
    assert_eq!(punch.card.unwrap().number, 2_071_338);
    assert_eq!(punch.backup_address, Some(0x108));
    assert_eq!(punch.punch.time.to_string(), "12:01:00.500");
    assert_eq!(
        punch.punch.day_of_week.map(chrono::Weekday::from),
        Some(chrono::Weekday::Sun)
    );

    let punch = reader.poll_punch().await.unwrap();
    assert_eq!(punch.card, None);

    // Punches that are transmitted by radio have an additional bit, and might be longer.
    let siac = [0x0f, 0x81, 0xc2, 0x91];
    let punch = [0x02, 0x00, 0x01, 0x00, 0x09, 0x09, 0x09, 0x07, 0x07];
    let parameters = [&[0x80, 0x2e][..], &siac, &punch].concat();
    station.send_raw(&encode(0xd3, &parameters)).await;
    let punch = reader.poll_punch().await.unwrap();
    assert_eq!(punch.station_code, 46);
    assert_eq!(punch.card.unwrap().number, 8_503_953);
    assert_eq!(punch.backup_address, None);
}

#[test]
fn futures_can_be_spawned() {
    fn assert_send<T: Send>(_: impl FnOnce(&'static mut Reader) -> T) {}
    fn assert_connect_send(_: impl Future<Output = sportident::Result<Reader>> + Send) {}

    assert_send(Reader::poll_card);
    assert_send(Reader::poll_card_with_owner_data);
    assert_send(Reader::poll_owner_data);
    assert_send(Reader::poll_punch);
    assert_send(Reader::beep_until_card_removed);
    assert_connect_send(Reader::connect("/dev/null"));
    assert_connect_send(Reader::auto_connect());
}
