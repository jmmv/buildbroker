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

//! Pool selection under lifecycle ownership and inherited build leases.

use crate::{
    client,
    descriptors::inherit,
    locks,
    protocol::{Request, Response, receive_when_ready, send},
    runtime::Paths,
};
use anyhow::{Context, Result, bail, ensure};
use fs2::FileExt;
use std::fs::File;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Keeps the admission lease and participant lock alive across execution.
pub(crate) struct Allocation {
    /// Path of the shared jobserver FIFO.
    pub(crate) fifo: PathBuf,
    /// Shared lock preventing replacement of a pool still used by builds.
    _participants: File,
    /// Connection retaining the implicit job token until the build exits.
    _lease: UnixStream,
}

/// Starts the service if needed and reserves an implicit token for execution.
pub(crate) fn acquire(server: &Path) -> Result<Allocation> {
    let paths = Paths::discover()?;
    let result = Command::new(server)
        .arg("start")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .status()
        .with_context(|| format!("cannot start buildbroker through {}", server.display()))?;
    ensure!(result.success(), "buildbroker startup failed");
    let lifecycle = locks::lifecycle(&paths)?;
    let participants = locks::private_file(&paths, "participants.lock", false)?;
    FileExt::lock_shared(&participants)?;
    let mut lease = client::connect(&paths)?.context("buildbroker stopped before admission")?;
    send(&mut lease, Request::Acquire)?;
    drop(lifecycle);
    let fifo = match receive_when_ready(&mut lease)? {
        Response::Granted { fifo } => fifo,
        Response::Error(error) => bail!("{error}"),
        response => bail!("unexpected admission response: {response:?}"),
    };
    ensure!(fifo == paths.directory.join("tokens"), "daemon granted an unexpected token FIFO");
    inherit(&participants)?;
    inherit(&lease)?;
    Ok(Allocation { fifo, _participants: participants, _lease: lease })
}
