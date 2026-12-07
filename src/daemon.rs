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

//! Control service and synchronized teardown.

use crate::accounting::Accounting;
use crate::admission::{self, Shared, State};
use crate::pool::Pool;
use crate::protocol::{Request, Response, receive, send};
use crate::runtime::Paths;
use anyhow::{Context, Result, ensure};
use log::warn;
use std::fs::{self, File, Permissions};
use std::io;
use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime};

/// Binds a private control socket after validating any stale socket path.
pub(crate) fn listen(paths: &Paths) -> Result<UnixListener> {
    match fs::symlink_metadata(paths.socket()) {
        Ok(metadata) => {
            ensure!(
                metadata.file_type().is_socket()
                    && metadata.uid() == fs::metadata(&paths.directory)?.uid(),
                "refusing to replace an unrelated control socket path"
            );
            fs::remove_file(paths.socket()).context("cannot remove stale control socket")?;
        }

        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error).context("cannot remove stale control socket"),
    }
    let listener = UnixListener::bind(paths.socket()).context("cannot bind control socket")?;
    fs::set_permissions(paths.socket(), Permissions::from_mode(0o600))?;
    listener.set_nonblocking(true)?;
    Ok(listener)
}

/// Dispatches one control request against synchronized daemon state.
fn handle(mut stream: UnixStream, shared: Shared) -> Result<()> {
    let request = match receive(&mut stream) {
        Ok(request) => request,
        Err(error) => {
            return send(&mut stream, Response::Error(format!("invalid control request: {error}")));
        }
    };
    let response = match request {
        Request::Acquire => return admission::acquire(&mut stream, &shared),
        Request::Stats { zero } => {
            let mut state = shared.lock().unwrap();
            if zero {
                state.accounting.reset(SystemTime::now());
            }
            match state.accounting.snapshot(&state.pool, state.active, state.draining) {
                Ok(stats) => Response::Stats(stats),
                Err(error) => Response::Error(format!("cannot collect statistics: {error:#}")),
            }
        }

        Request::Status => {
            let state = shared.lock().unwrap();
            Response::Status {
                active: state.active,
                draining: state.draining,
                jobs: state.pool.jobs,
                pid: std::process::id(),
                waiting: state.waiting,
            }
        }

        Request::Stop => {
            shared.lock().unwrap().draining = true;
            loop {
                let state = shared.lock().unwrap();
                if state.active == 0 && state.waiting == 0 {
                    break;
                }
                drop(state);
                thread::sleep(Duration::from_millis(5));
            }
            Response::Stopped
        }
    };
    send(&mut stream, response)
}

/// Accepts control connections until shutdown and removes owned runtime endpoints.
pub(crate) fn run(paths: &Paths, listener: UnixListener, _owner: File, pool: Pool) -> Result<()> {
    let accounting = Accounting::new(paths.socket(), SystemTime::now());
    let shared =
        Arc::new(Mutex::new(State { accounting, active: 0, draining: false, pool, waiting: 0 }));
    let mut handlers = Vec::new();
    let outcome = loop {
        let state = shared.lock().unwrap();
        if state.draining && state.active == 0 && state.waiting == 0 {
            break Ok(());
        }
        drop(state);
        match listener.accept() {
            Ok((stream, _)) => {
                let shared = Arc::clone(&shared);
                handlers.push(thread::spawn(move || {
                    if let Err(error) = handle(stream, shared) {
                        warn!("control request: {error:#}");
                    }
                }));
            }

            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(5))
            }

            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => break Err(error).context("cannot accept control request"),
        }
        let mut index = 0;
        while index < handlers.len() {
            if handlers[index].is_finished() {
                let _ = handlers.swap_remove(index).join();
            } else {
                index += 1;
            }
        }
    };
    drop(listener);
    for handler in handlers {
        let _ = handler.join();
    }
    fs::remove_file(paths.socket()).context("cannot remove control socket")?;
    fs::remove_file(&shared.lock().unwrap().pool.fifo).context("cannot remove token FIFO")?;
    outcome
}
