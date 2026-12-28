//! Prints the owners of all inserted cards.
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
        match reader.poll_owner_data().await {
            Ok(owner) => {
                println!("{owner:#?}");
                reader.beep_until_card_removed().await?;
            }
            Err(error) if error.is_recoverable() => eprintln!("{error}, please insert it again"),
            Err(error) => return Err(error),
        }
    }
}
