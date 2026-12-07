// BuildBroker
// Copyright 2026 Julio Merino.
// All rights reserved.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are
// met:
//
// * Redistributions of source code must retain the above copyright
//   notice, this list of conditions and the following disclaimer.
// * Redistributions in binary form must reproduce the above copyright
//   notice, this list of conditions and the following disclaimer in the
//   documentation and/or other materials provided with the distribution.
//
// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS
// "AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT
// LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR
// A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT
// OWNER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
// SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT
// LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
// DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
// THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
// (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
// OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.

//! Build admission and exact lease cleanup.

use crate::protocol::{Response, send};
use crate::{accounting::Accounting, pool::Pool};
use anyhow::{Result, bail};
use log::error;
use nix::errno::Errno;
use nix::sys::socket::{MsgFlags, recv};
use std::io::{self, Read};
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

/// Admission counters and the shared token pool, protected by one mutex.
pub(crate) struct State {
    /// Completed-build counters and daemon snapshot metadata.
    pub(crate) accounting: Accounting,
    /// Number of builds holding an implicit token.
    pub(crate) active: usize,
    /// Whether shutdown has begun and new builds must be rejected.
    pub(crate) draining: bool,
    /// Shared pool of available job tokens.
    pub(crate) pool: Pool,
    /// Number of requests queued for a token.
    pub(crate) waiting: usize,
}

/// Synchronized admission state shared by connection handlers.
pub(crate) type Shared = Arc<Mutex<State>>;

/// Removes a queued request from the waiting count on early exit.
struct Waiting<'a> {
    /// Admission state associated with this connection.
    shared: &'a Shared,
    /// Whether this request still contributes to the waiting count.
    queued: bool,
}

impl Drop for Waiting<'_> {
    /// Releases this connection's contribution to admission state.
    fn drop(&mut self) {
        if self.queued {
            self.shared.lock().unwrap().waiting -= 1;
        }
    }
}

/// Returns the reserved token when a build connection closes.
struct Lease {
    /// Whether the client received its allocation successfully.
    granted: bool,
    /// Admission state associated with this connection.
    shared: Shared,
    /// Exact byte reserved from the token pool.
    token: u8,
}

impl Drop for Lease {
    /// Releases this connection's contribution to admission state.
    fn drop(&mut self) {
        let mut state = self.shared.lock().unwrap();
        let outcome = state.pool.put(self.token);
        state.active -= 1;
        if self.granted {
            state.accounting.complete();
        }
        if state.active == 0
            && let Err(error) = state.pool.reconcile()
        {
            error!("cannot reconcile idle token pool: {error:#}");
            state.draining = true;
        }
        drop(state);
        if let Err(error) = outcome {
            error!("cannot return implicit job token: {error}");
        }
    }
}

/// Checks for client departure without consuming data or blocking.
fn disconnected(stream: &UnixStream) -> Result<bool> {
    let mut byte = [0];
    match recv(stream.as_raw_fd(), &mut byte, MsgFlags::MSG_PEEK | MsgFlags::MSG_DONTWAIT) {
        Ok(0) => Ok(true),
        Ok(_) => bail!("unexpected data while waiting for admission"),
        Err(Errno::EAGAIN | Errno::EINTR) => Ok(false),
        Err(Errno::ECONNRESET) => Ok(true),
        Err(error) => Err(error.into()),
    }
}

/// Waits for an implicit token and retains it until the client disconnects.
pub(crate) fn acquire(stream: &mut UnixStream, shared: &Shared) -> Result<()> {
    shared.lock().unwrap().waiting += 1;
    let mut waiting = Waiting { shared, queued: true };
    let mut lease = loop {
        if disconnected(stream)? {
            return Ok(());
        }
        let mut state = shared.lock().unwrap();
        if state.draining {
            state.waiting -= 1;
            waiting.queued = false;
            drop(state);
            send(stream, Response::Error("buildbroker is draining".into()))?;
            return Ok(());
        }
        if let Some(token) = state.pool.take()? {
            state.waiting -= 1;
            waiting.queued = false;
            state.active += 1;
            break Lease { granted: false, shared: Arc::clone(shared), token };
        }
        drop(state);
        thread::sleep(Duration::from_millis(5));
    };
    drop(waiting);
    let fifo = shared.lock().unwrap().pool.fifo.clone();
    send(stream, Response::Granted { fifo })?;
    lease.granted = true;
    stream.set_read_timeout(None)?;
    let mut bytes = [0; 256];
    loop {
        match stream.read(&mut bytes) {
            Ok(0) => break,
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error.into()),
        }
    }
    drop(lease);
    Ok(())
}

/// Unit tests for this module.
#[cfg(test)]
mod tests {
    use super::{State, acquire};
    use crate::runtime::Paths;
    use crate::{accounting::Accounting, pool::Pool};
    use std::net::Shutdown;
    use std::os::unix::net::UnixStream;
    use std::sync::{Arc, Mutex};
    use std::time::SystemTime;
    use tempfile::tempdir;

    #[test]
    fn test_failed_grant_returns_token_without_processing_build() {
        let root = tempdir().unwrap();
        let paths = Paths::prepare(root.path().join("runtime")).unwrap();
        let pool = Pool::create(&paths, 1).unwrap();
        let accounting = Accounting::new(paths.socket(), SystemTime::now());
        let shared = Arc::new(Mutex::new(State {
            accounting,
            active: 0,
            draining: false,
            pool,
            waiting: 0,
        }));
        let (client, mut server) = UnixStream::pair().unwrap();
        client.shutdown(Shutdown::Read).unwrap();
        assert!(acquire(&mut server, &shared).is_err());
        let state = shared.lock().unwrap();
        assert_eq!(0, state.active);
        assert_eq!(0, state.waiting);
        let snapshot =
            state.accounting.snapshot(&state.pool, state.active, state.draining).unwrap();
        assert_eq!(1, snapshot.available);
        assert_eq!(0, snapshot.processed_builds);
    }
}
