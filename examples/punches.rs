//! Prints all punches as they are sent out by a station in auto send mode.
//!
//! Finds the station automatically, unless its serial port is given as an argument.

use sportident::{Error, Reader};

#[tokio::main]
async fn main() -> Result<(), Error> {
    let mut reader = match std::env::args().nth(1) {
        Some(path) => Reader::connect(path).await?,
        None => Reader::auto_connect().await?,
    };

    loop {
        match reader.poll_punch().await {
            Ok(punch) => println!("{punch:#?}"),
            Err(error) if error.is_recoverable() => eprintln!("{error}"),
            Err(error) => return Err(error),
        }
    }
}
