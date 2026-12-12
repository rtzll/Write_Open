//! A cancellable loopback socket. ureq still owns HTTP framing and decoding.

use std::{
    io::{self, Read, Write},
    net::{Shutdown, SocketAddr, TcpStream},
    sync::{Arc, Condvar, Mutex},
    time::{Duration, Instant},
};

use ureq::unversioned::transport::{
    Buffers, ConnectionDetails, Connector, LazyBuffers, NextTimeout, Transport,
};

use super::SuggestError;

const CONNECT_SLICE: Duration = Duration::from_millis(50);

#[derive(Clone, Default)]
pub(crate) struct Cancellation(Arc<WaitState>);

#[derive(Default)]
struct WaitState {
    #[cfg(test)]
    provider: Option<super::TestProvider>,
    state: Mutex<Active>,
    wake: Condvar,
}

#[derive(Default)]
struct Active {
    cancelled: bool,
    socket: Option<TcpStream>,
}

impl Cancellation {
    #[cfg(test)]
    pub(crate) fn for_provider(provider: super::TestProvider) -> Self {
        Self(Arc::new(WaitState {
            provider: Some(provider),
            ..WaitState::default()
        }))
    }

    #[cfg(test)]
    pub(super) fn provider(&self) -> Option<&super::TestProvider> {
        self.0.provider.as_ref()
    }

    pub(crate) fn cancel(&self) {
        let socket = {
            let mut active = self.0.state.lock().unwrap();
            active.cancelled = true;
            active.socket.take()
        };
        if let Some(socket) = socket {
            let _ = socket.shutdown(Shutdown::Both);
        }
        self.0.wake.notify_all();
    }

    pub(crate) fn check(&self) -> Result<(), SuggestError> {
        if self.0.state.lock().unwrap().cancelled {
            Err(SuggestError::Cancelled)
        } else {
            Ok(())
        }
    }

    pub(super) fn wait(&self, duration: Duration, deadline: Instant) -> Result<(), SuggestError> {
        let remaining = deadline.saturating_duration_since(Instant::now());
        let (active, _) = self
            .0
            .wake
            .wait_timeout_while(
                self.0.state.lock().unwrap(),
                duration.min(remaining),
                |active| !active.cancelled,
            )
            .unwrap();
        if active.cancelled {
            Err(SuggestError::Cancelled)
        } else if Instant::now() >= deadline {
            Err(SuggestError::TimedOut)
        } else {
            Ok(())
        }
    }

    pub(super) fn connect(
        &self,
        address: SocketAddr,
        deadline: Instant,
    ) -> Result<(OneSocket, SocketLease<'_>), SuggestError> {
        loop {
            self.check()?;
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(SuggestError::TimedOut);
            }
            match TcpStream::connect_timeout(&address, remaining.min(CONNECT_SLICE)) {
                Ok(socket) => {
                    let mut active = self.0.state.lock().unwrap();
                    if active.cancelled {
                        return Err(SuggestError::Cancelled);
                    }
                    active.socket = Some(
                        socket
                            .try_clone()
                            .map_err(|_| SuggestError::RequestFailed)?,
                    );
                    return Ok((
                        OneSocket(Mutex::new(Some(socket))),
                        SocketLease(&self.0.state),
                    ));
                }
                Err(error) if error.kind() == io::ErrorKind::TimedOut => {}
                Err(_) => return Err(SuggestError::RequestFailed),
            }
        }
    }
}

pub(super) struct SocketLease<'a>(&'a Mutex<Active>);

impl Drop for SocketLease<'_> {
    fn drop(&mut self) {
        self.0.lock().unwrap().socket = None;
    }
}

/// Each attempt uses a new socket to the confirmed numeric loopback address.
#[derive(Debug)]
pub(super) struct OneSocket(Mutex<Option<TcpStream>>);

impl Connector for OneSocket {
    type Out = SocketTransport;

    fn connect(
        &self,
        details: &ConnectionDetails<'_>,
        _: Option<()>,
    ) -> Result<Option<Self::Out>, ureq::Error> {
        let stream = self
            .0
            .lock()
            .unwrap()
            .take()
            .ok_or(ureq::Error::ConnectionFailed)?;
        let buffers = LazyBuffers::new(
            details.config.input_buffer_size(),
            details.config.output_buffer_size(),
        );
        Ok(Some(SocketTransport { stream, buffers }))
    }
}

#[derive(Debug)]
pub(super) struct SocketTransport {
    stream: TcpStream,
    buffers: LazyBuffers,
}

impl Transport for SocketTransport {
    fn buffers(&mut self) -> &mut dyn Buffers {
        &mut self.buffers
    }

    fn transmit_output(&mut self, amount: usize, timeout: NextTimeout) -> Result<(), ureq::Error> {
        self.stream.set_write_timeout(socket_timeout(timeout)?)?;
        self.stream
            .write_all(&self.buffers.output()[..amount])
            .map_err(|error| transport_error(error, timeout))
    }

    fn await_input(&mut self, timeout: NextTimeout) -> Result<bool, ureq::Error> {
        self.stream.set_read_timeout(socket_timeout(timeout)?)?;
        let size = self
            .stream
            .read(self.buffers.input_append_buf())
            .map_err(|error| transport_error(error, timeout))?;
        self.buffers.input_appended(size);
        Ok(size > 0)
    }

    fn is_open(&mut self) -> bool {
        // The agent keeps no idle connections.
        false
    }
}

fn socket_timeout(timeout: NextTimeout) -> Result<Option<Duration>, ureq::Error> {
    if timeout.after.is_zero() {
        Err(ureq::Error::Timeout(timeout.reason))
    } else {
        Ok(timeout.not_zero().map(|duration| *duration))
    }
}

fn transport_error(error: io::Error, timeout: NextTimeout) -> ureq::Error {
    match error.kind() {
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => ureq::Error::Timeout(timeout.reason),
        _ => error.into(),
    }
}
