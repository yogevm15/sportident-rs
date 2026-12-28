use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::time::{timeout, timeout_at, Instant};

use crate::error::{DecoderError, Error, Result};
use crate::protocol::command::Command;
use crate::protocol::frame::{Decoder, Received, ACK};
use crate::protocol::message::Message;

/// How long a station might take to answer a command.
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(2);

/// The longest pause within a message. A byte takes 2 ms at the low baud rate.
const INTER_BYTE_TIMEOUT: Duration = Duration::from_millis(500);

/// Exchanges messages with a station.
#[derive(Debug)]
pub struct Connection<T> {
    stream: T,
    decoder: Decoder,
    last_received: Instant,
}

impl<T> Connection<T> {
    pub fn new(stream: T) -> Self {
        Self {
            stream,
            decoder: Decoder::default(),
            last_received: Instant::now(),
        }
    }

    pub const fn stream_mut(&mut self) -> &mut T {
        &mut self.stream
    }

    pub fn discard_received(&mut self) {
        self.decoder = Decoder::default();
    }
}

impl<T: AsyncRead + AsyncWrite + Unpin> Connection<T> {
    /// Waits for the next message.
    ///
    /// This is cancel safe. After [`Error::DecoderError`], it continues with the next message.
    pub async fn receive(&mut self) -> Result<Received<Message>> {
        loop {
            if let Some(received) = self.decoder.next() {
                return Ok(match received? {
                    Received::Message(frame) => Received::Message(frame.try_into()?),
                    Received::Nak => Received::Nak,
                });
            }

            let is_within_message = !self.decoder.buffer.is_empty();
            // This does not depend on when this method was called, because that might happen, and be
            // cancelled, many times while waiting.
            let deadline = self.last_received + INTER_BYTE_TIMEOUT;
            let read = self.stream.read_buf(&mut self.decoder.buffer);
            let read_bytes = if is_within_message {
                // Otherwise noise that looks like the start of a message would swallow the next ones.
                let Ok(read_bytes) = timeout_at(deadline, read).await else {
                    self.decoder.discard_incomplete();
                    return Err(DecoderError::IncompleteMessage.into());
                };
                read_bytes?
            } else {
                read.await?
            };

            if read_bytes == 0 {
                return Err(Error::PortClosed);
            }

            let now = Instant::now();
            if !is_within_message && now > deadline {
                self.decoder.line_was_quiet();
            }
            self.last_received = now;
        }
    }

    /// Sends a command and waits for its response.
    ///
    /// `select` is called with each received message until it recognizes the response. Stations may
    /// send messages at any time, so others can arrive in between.
    pub async fn request<R>(
        &mut self,
        command: Command,
        select: impl FnMut(Message) -> Option<Result<R>>,
    ) -> Result<R> {
        timeout(RESPONSE_TIMEOUT, async {
            self.send(&command.encode()).await?;
            self.receive_response(select).await
        })
        .await
        .unwrap_or(Err(Error::Timeout))
    }

    async fn receive_response<R>(
        &mut self,
        mut select: impl FnMut(Message) -> Option<Result<R>>,
    ) -> Result<R> {
        let mut last_error = None;
        loop {
            let received = match last_error.take() {
                None => self.receive().await,
                // The error might have been caused by the rest of an earlier message, so the
                // response could still be on its way. If not, there is no need to wait for long.
                Some(error) => match timeout(INTER_BYTE_TIMEOUT, self.receive()).await {
                    Ok(received) => received,
                    Err(_) => return Err(Error::DecoderError(error)),
                },
            };
            match received {
                Ok(Received::Nak) => return Err(Error::CommandRejected),
                Ok(Received::Message(message)) => {
                    if let Some(response) = select(message) {
                        return response;
                    }
                }
                Err(Error::DecoderError(error)) => last_error = Some(error),
                Err(error) => return Err(error),
            }
        }
    }

    pub async fn acknowledge(&mut self) -> Result<()> {
        self.send(&[ACK]).await
    }

    async fn send(&mut self, bytes: &[u8]) -> Result<()> {
        self.stream.write_all(bytes).await?;
        self.stream.flush().await?;
        Ok(())
    }
}
