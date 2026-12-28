//! Connects to a simulated station through a pseudo terminal.
//!
//! Only on Linux, because others don't support baud rates for them.

#![cfg(target_os = "linux")]

mod common;

use std::time::Duration;

use common::{configuration, message, HANDSHAKE, READOUT};
use sportident::{Reader, SerialStream};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_serial::SerialPort;

/// Answers with garbage until the baud rate is right.
async fn serve(mut station: SerialStream, baud_rate: u32) {
    let mut buffer = [0; 64];
    loop {
        let Ok(length) = station.read(&mut buffer).await else {
            // Nobody has opened the other side yet.
            tokio::time::sleep(Duration::from_millis(10)).await;
            continue;
        };
        let response = if station.baud_rate().unwrap() != baud_rate {
            vec![0x02, 0x9a, 0x05, 0x15, 0x02]
        } else if buffer[..length].starts_with(&[0xff, 0x02, 0x02, 0xf0]) {
            message(0xf0, &[0x4d])
        } else {
            message(0x83, &configuration(READOUT, HANDSHAKE))
        };
        station.write_all(&response).await.unwrap();
    }
}

#[tokio::test]
async fn detects_baud_rate() {
    for baud_rate in [38400, 4800] {
        let (station, host_side) = SerialStream::pair().unwrap();
        let path = host_side.name().unwrap();
        // It would lock the port.
        drop(host_side);

        tokio::select! {
            reader = Reader::connect(path) => {
                assert_eq!(reader.unwrap().system_configuration().station_code, 31);
            }
            () = serve(station, baud_rate) => unreachable!(),
        }
    }
}
