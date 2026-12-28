//! A scripted SPORTident station, which is connected through an in-memory stream.
//!
//! It implements the protocol independently of the crate, so that a mistake is not made twice.

#![allow(dead_code)]

use std::fmt::Write;
use std::time::Duration;

use chrono::NaiveTime;
use sportident::{CardOwnerData, CardReadout, DayOfWeek, Reader, WeekCounter};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};

pub const BLOCK_SIZE: usize = 128;
pub const NAK: u8 = 0x15;
pub const ACK: u8 = 0x06;

pub const HANDSHAKE: u8 = 0b101;
pub const AUTO_SEND: u8 = 0b011;
pub const READOUT: u8 = 0x05;
pub const BEACON_READOUT: u8 = 0x15;
pub const CONTROL: u8 = 0x02;

pub struct Station {
    pub stream: DuplexStream,
}

impl Station {
    /// Connects a reader to a station that is programmed for reading out cards.
    pub async fn readout() -> (Reader<DuplexStream>, Self) {
        Self::connect(READOUT, HANDSHAKE).await
    }

    pub async fn connect(mode: u8, protocol: u8) -> (Reader<DuplexStream>, Self) {
        let (host, stream) = tokio::io::duplex(4096);
        let mut station = Self { stream };
        let (reader, ()) = tokio::join!(Reader::from_stream(host), async {
            station.expect(0xf0, &[0x4d]).await;
            station.send(0xf0, &[0x4d]).await;
            station.expect(0x83, &[0x00, 0x80]).await;
            station.send(0x83, &configuration(mode, protocol)).await;
        });
        (reader.expect("failed to connect"), station)
    }

    /// Receives a command, which has to be the given one.
    pub async fn expect(&mut self, command: u8, parameters: &[u8]) {
        let received = self.receive().await;
        assert_eq!(received, (command, parameters.to_vec()));
    }

    pub async fn receive(&mut self) -> (u8, Vec<u8>) {
        let mut start = [0; 5];
        self.stream.read_exact(&mut start).await.unwrap();
        let [0xff, 0x02, 0x02, command, length] = start else {
            panic!("invalid start of a command: {start:02x?}");
        };
        let mut rest = vec![0; usize::from(length) + 3];
        self.stream.read_exact(&mut rest).await.unwrap();
        let (parameters, trailer) = rest.split_at(length.into());
        let [crc1, crc0] = crc(command, parameters);
        assert_eq!(trailer, [crc1, crc0, 0x03]);
        (command, parameters.to_vec())
    }

    /// Asserts that the reader does not send anything.
    pub async fn expect_silence(&mut self) {
        let byte = tokio::time::timeout(Duration::from_secs(60), self.stream.read_u8()).await;
        assert!(byte.is_err(), "unexpectedly received {byte:02x?}");
    }

    /// Sends a message from the station with the code number 31.
    pub async fn send(&mut self, command: u8, data: &[u8]) {
        self.send_raw(&message(command, data)).await;
    }

    pub async fn send_raw(&mut self, bytes: &[u8]) {
        self.stream.write_all(bytes).await.unwrap();
    }

    /// Announces a card and answers all requests for its blocks until the reader has got enough.
    ///
    /// Returns the numbers of the requested blocks.
    pub async fn serve(&mut self, detected: u8, number: u32, memory: &[u8]) -> Vec<u8> {
        self.send(detected, &number.to_be_bytes()).await;
        let mut requests = vec![];
        // Time is paused, so this only elapses when there is nothing else left to do.
        while let Ok((command, parameters)) =
            tokio::time::timeout(Duration::from_secs(1), self.receive()).await
        {
            let expected_command = match detected {
                0xe5 => 0xb1,
                0xe6 => 0xe1,
                _ => 0xef,
            };
            assert_eq!(command, expected_command);
            let block = parameters.first().copied().unwrap_or_default();
            requests.push(block);

            let start = usize::from(block) * BLOCK_SIZE;
            let mut response = parameters;
            response.extend(&memory[start..start + BLOCK_SIZE]);
            self.send(command, &response).await;
        }
        requests
    }
}

/// Encodes a message from the station with the code number 31.
pub fn message(command: u8, data: &[u8]) -> Vec<u8> {
    encode(command, &[&[0, 31], data].concat())
}

/// Encodes a message whose parameters include the code number of the station.
pub fn encode(command: u8, parameters: &[u8]) -> Vec<u8> {
    let length = u8::try_from(parameters.len()).unwrap();
    let start = [0x02, command, length];
    let end = crc(command, parameters);
    [&start, parameters, &end, &[0x03]].concat()
}

/// The system memory, preceded by its address.
pub fn configuration(mode: u8, protocol: u8) -> Vec<u8> {
    let mut memory = vec![0; 128];
    memory[0x0b..0x0d].copy_from_slice(&[0x91, 0x97]);
    memory[0x71..0x75].copy_from_slice(&[mode, 31, 0b101, protocol]);
    memory.insert(0, 0x00);
    memory
}

/// The remainder of a polynomial division, whereas the crate uses a shift register.
fn crc(command: u8, parameters: &[u8]) -> [u8; 2] {
    let mut data = vec![command, u8::try_from(parameters.len()).unwrap()];
    data.extend(parameters);
    if data.len() > 2 {
        data.resize((data.len() / 2 + 1) * 2, 0);
    }

    for bit in 0..(data.len() - 2) * 8 {
        if data[bit / 8] & 0x80 >> (bit % 8) != 0 {
            // x^16 + x^15 + x^2 + 1
            for exponent in [0, 1, 14, 16] {
                let bit = bit + exponent;
                data[bit / 8] ^= 0x80 >> (bit % 8);
            }
        }
    }
    [data[data.len() - 2], data[data.len() - 1]]
}

/// The recorded memory of a card and what is expected to be read from it.
pub struct Fixture {
    pub memory: Vec<u8>,
    pub expected: String,
}

impl Fixture {
    pub fn parse(text: &str) -> Self {
        // Git might have converted the line endings.
        let text = text.replace("\r\n", "\n");
        let (memory, expected) = text.split_once("---\n").unwrap();
        let memory: String = memory
            .lines()
            .filter(|line| !line.starts_with('#'))
            .collect();
        Self {
            memory: hex::decode(memory).unwrap(),
            expected: expected.to_string(),
        }
    }
}

pub fn format_readout(readout: &CardReadout) -> String {
    let mut text = format!(
        "number: {}\ntype: {:?}\n",
        readout.card_number, readout.card_type
    );
    let mut line =
        |name, time: Option<NaiveTime>, day: Option<DayOfWeek>, week: Option<WeekCounter>, code| {
            write!(text, "{name}:").unwrap();
            if let Some(time) = time {
                write!(text, " {time}").unwrap();
            }
            if let Some(day) = day {
                write!(text, " {}", chrono::Weekday::from(day)).unwrap();
            }
            if let Some(week) = week {
                write!(text, " week {}", week as u8 + 1).unwrap();
            }
            if let Some(code) = code {
                write!(text, " code {code}").unwrap();
            }
            text.push('\n');
        };

    if let Some(check) = &readout.check {
        let code = Some(check.code);
        line(
            "check",
            check.time,
            check.day_of_week,
            check.week_counter,
            code,
        );
    }
    for (name, punch) in [("start", &readout.start), ("finish", &readout.finish)] {
        if let Some(punch) = punch {
            line(
                name,
                punch.time(),
                punch.day_of_week(),
                punch.week_counter(),
                punch.code(),
            );
        }
    }
    for punch in &readout.punches {
        let code = Some(punch.code);
        line(
            "punch",
            punch.time,
            punch.day_of_week,
            punch.week_counter,
            code,
        );
    }
    text
}

pub fn format_owner_data(owner: &CardOwnerData) -> String {
    let mut text = format!(
        "first_name: {}\nlast_name: {}\n",
        owner.first_name, owner.last_name
    );
    for (name, value) in [
        ("gender", &owner.gender),
        ("birthday", &owner.birthday),
        ("club", &owner.club),
        ("email", &owner.email),
        ("phone", &owner.phone),
        ("city", &owner.city),
        ("street", &owner.street),
        ("zip", &owner.zip),
        ("country", &owner.country),
    ] {
        if let Some(value) = value {
            writeln!(text, "{name}: {value}").unwrap();
        }
    }
    text
}
