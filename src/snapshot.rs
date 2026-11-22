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

//! In-memory service statistics exchanged over the control protocol.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::SystemTime;

/// A point-in-time service observation; native token holders can change concurrently.
#[derive(Debug, Deserialize, Serialize)]
pub struct Stats {
    /// Number of admitted builds whose leases remain open.
    pub active_builds: usize,
    /// Bytes currently available in the native token FIFO.
    pub available: usize,
    /// Whether independent admissions are being rejected.
    pub draining: bool,
    /// Native token FIFO path.
    pub fifo: PathBuf,
    /// Maximum shared parallelism.
    pub jobs: usize,
    /// Daemon process identifier.
    pub pid: u32,
    /// Admitted leases completed since the last reset, including failed commands.
    pub processed_builds: u64,
    /// Time cumulative accounting was most recently reset.
    pub reset: SystemTime,
    /// Listening control socket path.
    pub socket: PathBuf,
    /// Time this daemon started.
    pub started: SystemTime,
    /// Capacity reserved, held by native clients, or lost by native clients.
    pub unavailable: usize,
}
