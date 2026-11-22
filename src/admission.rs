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

use crate::pool::Pool;
use crate::protocol::{Response, send};
use anyhow::{Result, bail};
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
    /// Admission state associated with this connection.
    shared: Shared,
    /// Exact byte reserved from the token pool.
    token: u8,
}

impl Drop for Lease {
    /// Releases this connection's contribution to admission state.
    fn drop(&mut self) {
        let mut state = self.shared.lock().unwrap();
        if let Err(error) = state.pool.put(self.token) {
            eprintln!("cannot return implicit job token: {error}");
        }
        state.active -= 1;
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
    let lease = loop {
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
            break Lease { shared: Arc::clone(shared), token };
        }
        drop(state);
        thread::sleep(Duration::from_millis(5));
    };
    drop(waiting);
    let fifo = shared.lock().unwrap().pool.fifo.clone();
    send(stream, Response::Granted { fifo })?;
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
