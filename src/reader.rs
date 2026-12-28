use std::borrow::Cow;
use std::time::Duration;

use serialport::{SerialPortType, UsbPortInfo};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio_serial::{ClearBuffer, SerialPort, SerialPortBuilderExt, SerialStream};

use crate::card::{Card, CardContent, CardMemory, CardOwnerData, CardPunch, CardReadout};
use crate::connection::Connection;
use crate::error::{Error, Result};
use crate::protocol::command::Command;
use crate::protocol::frame::Received;
use crate::protocol::message::Message;
use crate::protocol::system_configuration::{
    ProtocolConfiguration, StationMode, SystemConfiguration,
};
use crate::protocol::Block;

const HIGH_SPEED_BAUD_RATE: u32 = 38400;
const LOW_SPEED_BAUD_RATE: u32 = 4800;

/// How often reading a block of a card is attempted if the transmission is disturbed.
const BLOCK_READ_ATTEMPTS: usize = 3;

/// How long to wait before a rejected command is repeated.
const REJECTION_DELAY: Duration = Duration::from_millis(100);

/// A connection to a SPORTident station.
///
/// All operations need a Tokio runtime with both IO and time enabled.
#[derive(Debug)]
pub struct Reader<T = SerialStream> {
    connection: Connection<T>,
    system_configuration: SystemConfiguration,
    /// A card that was inserted while another one was still being read.
    pending_card: Option<Card>,
}

impl Reader {
    /// Connects to the station at the specified serial port, for example `/dev/ttyUSB0` or `COM3`.
    ///
    /// Cards that are inserted and punches that are made before this has finished are not reported.
    pub async fn connect<'a>(path: impl Into<Cow<'a, str>> + Send) -> Result<Self> {
        // The port is opened in exclusive mode by default.
        let port = tokio_serial::new(path, HIGH_SPEED_BAUD_RATE).open_native_async()?;
        port.clear(ClearBuffer::All)?;

        let mut connection = Connection::new(port);
        match set_master_mode(&mut connection).await {
            // This is what a wrong baud rate looks like.
            Err(Error::Timeout | Error::DecoderError(_)) => {
                let port = connection.stream_mut();
                port.set_baud_rate(LOW_SPEED_BAUD_RATE)?;
                port.clear(ClearBuffer::All)?;
                connection.discard_received();
                set_master_mode(&mut connection).await?;
            }
            result => result?,
        }

        Self::from_connection(connection).await
    }

    /// Connects to the first station that is found on any USB port.
    ///
    /// Fails with [`Error::NoReaderDetected`] if there is none, or with the reason why the last one
    /// could not be used.
    pub async fn auto_connect() -> Result<Self> {
        const SPORTIDENT_VENDOR_ID: u16 = 0x10c4;
        const SPORTIDENT_READER_PRODUCT_ID: u16 = 0x800a;

        let mut last_error = Error::NoReaderDetected;
        for port in serialport::available_ports()? {
            if let SerialPortType::UsbPort(UsbPortInfo {
                vid: SPORTIDENT_VENDOR_ID,
                pid: SPORTIDENT_READER_PRODUCT_ID,
                ..
            }) = port.port_type
            {
                match Self::connect(port.port_name).await {
                    Ok(reader) => return Ok(reader),
                    Err(error) => last_error = error,
                }
            }
        }

        Err(last_error)
    }
}

impl<T: AsyncRead + AsyncWrite + Unpin> Reader<T> {
    /// Connects to a station over any stream, for example a serial port that is forwarded over TCP.
    ///
    /// Unlike [`connect`](Reader::connect), this can't find out the baud rate, so it already has to
    /// be correct.
    pub async fn from_stream(stream: T) -> Result<Self> {
        let mut connection = Connection::new(stream);
        set_master_mode(&mut connection).await?;
        Self::from_connection(connection).await
    }

    async fn from_connection(mut connection: Connection<T>) -> Result<Self> {
        let system_configuration = connection
            .request(Command::GetSystemConfiguration, |message| match message {
                Message::SystemConfiguration(configuration) => Some(Ok(*configuration)),
                _ => None,
            })
            .await?;

        Ok(Self {
            connection,
            system_configuration,
            pending_card: None,
        })
    }

    /// The configuration of the station at the time of connecting to it.
    pub const fn system_configuration(&self) -> &SystemConfiguration {
        &self.system_configuration
    }

    /// Confirms that the card was read, so that the station beeps and flashes until it is removed.
    pub async fn beep_until_card_removed(&mut self) -> Result<()> {
        self.connection.acknowledge().await
    }

    /// Waits for a card and reads its punches.
    ///
    /// The station must be in readout mode, using the extended protocol and handshake.
    ///
    /// # Errors
    ///
    /// If [`Error::is_recoverable`] returns true, only this card could not be read. Call this again
    /// and have the card inserted once more, as stations announce each card only once.
    ///
    /// # Cancel safety
    ///
    /// This can be cancelled while waiting for a card. If it is cancelled while reading one, that
    /// card has to be inserted again.
    pub async fn poll_card(&mut self) -> Result<CardReadout> {
        self.poll_card_content().await
    }

    /// Waits for a card and reads its punches as well as the data of its owner.
    ///
    /// Apart from that, this is the same as [`poll_card`](Self::poll_card).
    pub async fn poll_card_with_owner_data(&mut self) -> Result<(CardReadout, CardOwnerData)> {
        self.poll_card_content().await
    }

    /// Waits for a card and reads the data of its owner.
    ///
    /// Apart from that, this is the same as [`poll_card`](Self::poll_card).
    pub async fn poll_owner_data(&mut self) -> Result<CardOwnerData> {
        self.poll_card_content().await
    }

    /// Waits for the station to send out a punch.
    ///
    /// The station must use the extended protocol and auto send. This is cancel safe.
    ///
    /// # Errors
    ///
    /// If [`Error::is_recoverable`] returns true, a punch might have been lost, but the next one can
    /// still be received.
    pub async fn poll_punch(&mut self) -> Result<CardPunch> {
        let protocol = self.system_configuration.protocol_configuration;
        if !protocol.contains(ProtocolConfiguration::EXTENDED_PROTOCOL) {
            return Err(Error::NotExtendedProtocolMode);
        }
        if !protocol.contains(ProtocolConfiguration::AUTO_SEND_OUT) {
            return Err(Error::NotAutoSendMode);
        }

        loop {
            if let Received::Message(Message::Punch(punch)) = self.connection.receive().await? {
                return Ok(punch);
            }
        }
    }

    async fn poll_card_content<C: CardContent>(&mut self) -> Result<C> {
        let card = self.wait_for_card().await?;
        let memory = self.read_card::<C>(card).await?;
        Ok(C::decode(&memory))
    }

    async fn wait_for_card(&mut self) -> Result<Card> {
        let protocol = self.system_configuration.protocol_configuration;
        if !protocol.contains(ProtocolConfiguration::EXTENDED_PROTOCOL) {
            return Err(Error::NotExtendedProtocolMode);
        }
        if !matches!(
            self.system_configuration.mode,
            StationMode::Readout | StationMode::BeaconReadout
        ) {
            return Err(Error::NotReadoutMode);
        }
        // According to the programmer's guide, cards are only announced if handshake is enabled. If
        // neither mode is, it is not known what the station does, so it gets the benefit of the doubt.
        if protocol.contains(ProtocolConfiguration::AUTO_SEND_OUT)
            && !protocol.contains(ProtocolConfiguration::HANDSHAKE)
        {
            return Err(Error::NotHandshakeMode);
        }

        if let Some(card) = self.pending_card.take() {
            return Ok(card);
        }

        loop {
            if let Received::Message(Message::CardInserted(card)) =
                self.connection.receive().await?
            {
                return Ok(card);
            }
        }
    }

    async fn read_card<C: CardContent>(&mut self, card: Card) -> Result<CardMemory> {
        if !card.card_type.is_readable() {
            return Err(Error::UnsupportedCard(card));
        }

        let first_block = self.read_card_block(card, 0).await?;
        let mut memory = CardMemory::new(card, &first_block)?;
        for number in C::required_blocks(card.card_type, &first_block) {
            if number != 0 {
                let block = self.read_card_block(card, number).await?;
                memory.insert(number, &block);
            }
        }
        Ok(memory)
    }

    async fn read_card_block(&mut self, card: Card, number: u8) -> Result<Box<Block>> {
        let mut attempt = 1;
        loop {
            match self.try_read_card_block(card, number).await {
                Err(Error::Timeout | Error::DecoderError(_)) if attempt < BLOCK_READ_ATTEMPTS => {
                    attempt += 1;
                }
                // The station might only be busy. If it says that the card is gone, the next attempt
                // will notice.
                Err(Error::CommandRejected) if attempt < BLOCK_READ_ATTEMPTS => {
                    attempt += 1;
                    tokio::time::sleep(REJECTION_DELAY).await;
                }
                Err(Error::CommandRejected) => return Err(Error::CardRemovedWhileReadingData),
                result => return result,
            }
        }
    }

    async fn try_read_card_block(&mut self, card: Card, block_number: u8) -> Result<Box<Block>> {
        let command = Command::ReadCardBlock {
            card_type: card.card_type,
            number: block_number,
        };
        let pending_card = &mut self.pending_card;

        self.connection
            .request(command, |message| match message {
                // Others are late responses to requests that were given up.
                Message::CardBlock { number, data } if number == block_number => Some(Ok(data)),
                // This might still be about the previous card.
                Message::CardRemoved(number)
                    if number.is_none_or(|number| card.has_si_number(number)) =>
                {
                    Some(Err(Error::CardRemovedWhileReadingData))
                }
                Message::CardInserted(inserted_card) if inserted_card != card => {
                    *pending_card = Some(inserted_card);
                    Some(Err(Error::CardRemovedWhileReadingData))
                }
                _ => None,
            })
            .await
    }
}

async fn set_master_mode<T>(connection: &mut Connection<T>) -> Result<()>
where
    T: AsyncRead + AsyncWrite + Unpin,
{
    connection
        .request(Command::SetMasterMode, |message| {
            matches!(message, Message::MasterSlaveModeSet).then_some(Ok(()))
        })
        .await
}
