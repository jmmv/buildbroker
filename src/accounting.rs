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

//! Daemon-lifetime counters and observational statistics snapshots.

use crate::pool::Pool;
use crate::snapshot::Stats;
use anyhow::{Context, Result};
use std::path::PathBuf;
use std::time::SystemTime;

/// Daemon-lifetime counters and snapshot metadata.
pub(crate) struct Accounting {
    /// Completed builds since the last reset.
    processed: u64,
    /// Time of the most recent counter reset.
    reset: SystemTime,
    /// Control socket included in statistics snapshots.
    socket: PathBuf,
    /// Time at which this daemon started.
    started: SystemTime,
}

impl Accounting {
    /// Initializes counters for a newly started daemon.
    pub(crate) fn new(socket: PathBuf, started: SystemTime) -> Self {
        Self { processed: 0, reset: started, socket, started }
    }

    /// Records one successfully admitted build completion.
    pub(crate) fn complete(&mut self) {
        self.processed = self.processed.saturating_add(1);
    }

    /// Clears completed-build accounting and records the reset time.
    pub(crate) fn reset(&mut self, now: SystemTime) {
        self.processed = 0;
        self.reset = now;
    }

    /// Observes pool availability and combines it with daemon counters.
    pub(crate) fn snapshot(&self, pool: &Pool, active: usize, draining: bool) -> Result<Stats> {
        let available = pool.available()?;
        let unavailable = pool
            .jobs
            .checked_sub(available)
            .context("token availability exceeds configured capacity")?;
        Ok(Stats {
            active_builds: active,
            available,
            draining,
            fifo: pool.fifo.clone(),
            jobs: pool.jobs,
            pid: std::process::id(),
            processed_builds: self.processed,
            reset: self.reset,
            socket: self.socket.clone(),
            started: self.started,
            unavailable,
        })
    }
}

/// Unit tests for this module.
#[cfg(test)]
mod tests {
    use super::Accounting;
    use std::time::{Duration, SystemTime};

    #[test]
    fn test_accounting_completion_and_reset() {
        let started = SystemTime::UNIX_EPOCH + Duration::from_secs(1);
        let reset = started + Duration::from_secs(2);
        let mut accounting = Accounting::new("/runtime/control.sock".into(), started);
        assert_eq!(0, accounting.processed);
        assert_eq!(started, accounting.reset);
        accounting.complete();
        accounting.complete();
        assert_eq!(2, accounting.processed);
        accounting.reset(reset);
        assert_eq!(0, accounting.processed);
        assert_eq!(reset, accounting.reset);
        assert_eq!(started, accounting.started);
        accounting.complete();
        assert_eq!(1, accounting.processed);
    }
}
