[![crates.io version badge](https://img.shields.io/crates/v/sportident.svg)](https://crates.io/crates/sportident)
[![Documentation](https://docs.rs/sportident/badge.svg)](https://docs.rs/sportident)

# Introduction

`sportident-rs` is a Rust crate that provides an implementation of the SportIdent reader protocol, allowing you to
communicate with SportIdent devices via a serial port connection. SportIdent is a widely used timing system in various
sports, such as orienteering, skiing, and running events.

# Features

- Read the punches and the owner data of inserted cards. Supports SI-Card5, 6, 6*, 8, 9, 10, 11, SIAC, pCard and
  ComCard Up/Pro.
- Receive punches from stations in auto send mode.
- Read the configuration of the station.

SI-Card5, 6 and 6* are implemented according to the documentation, but have not been tested with real cards yet.

# Usage

Connect to a station, wait for a card and read it:

```rust,no_run
# async fn example() -> sportident::Result<()> {
// Or `Reader::connect("/dev/ttyUSB0")`, to use a specific serial port.
let mut reader = sportident::Reader::auto_connect().await?;

let card = reader.poll_card().await?;
println!("{} made {} punches", card.card_number, card.punches.len());

// Tell the owner that the card can be removed.
reader.beep_until_card_removed().await?;
# Ok(())
# }
```

An error usually just means that the card was removed too early. `Error::is_recoverable` tells whether it is worth to
try again, as shown in the [examples](https://github.com/yogevm15/sportident-rs/tree/master/examples).

The station has to be of the series 7/8 or newer, with the "extended protocol" enabled in SPORTident Config+. For
reading cards, it also has to be in the "readout" operating mode with "handshake" enabled. For receiving punches, "auto
send" has to be enabled instead.

# Cargo features

- `libudev`: On Linux, find the serial ports with `libudev` instead of scanning `/sys`. This requires `libudev-dev` (or
  similar) to be installed.

# Roadmap

- [ ] Configure SportIdent stations (set time, clear memory, etc.)
- [ ] Configure SportIdent cards (set name, email, etc.)
