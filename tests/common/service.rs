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

//! Isolated daemon ownership for integration tests.

use assert_cmd::Command;
use std::path::PathBuf;
use std::process::{Child, Command as ProcessCommand};
use std::thread;
use std::time::{Duration, Instant};
use tempfile::{TempDir, tempdir};

/// Locates a test executable in the Cargo build directory.
pub(crate) fn binary(name: &str) -> PathBuf {
    assert_eq!("buildbroker", name);
    PathBuf::from(env!("CARGO_BIN_EXE_buildbroker"))
}

/// Polls a condition until it succeeds or the test deadline expires.
pub(crate) fn wait(mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !condition() {
        assert!(Instant::now() < deadline, "condition did not become ready");
        thread::sleep(Duration::from_millis(5));
    }
}

/// Terminates and reaps a child process when the guard leaves scope.
pub(crate) struct ChildGuard(
    /// Process to terminate and reap on scope exit.
    pub(crate) Child,
);

impl Drop for ChildGuard {
    /// Terminates and reaps the guarded child process.
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Isolated runtime directory and commands for a test daemon.
pub(crate) struct Service {
    /// Temporary directory owning all files for this test service.
    pub(crate) root: TempDir,
    /// Private runtime directory used by the test daemon.
    pub(crate) runtime: PathBuf,
}

impl Service {
    /// Creates an isolated service environment in a temporary directory.
    pub(crate) fn new() -> Self {
        let root = tempdir().unwrap();
        let runtime = root.path().join("runtime");
        Self { root, runtime }
    }

    /// Creates a process command with the isolated service environment.
    pub(crate) fn process(&self) -> ProcessCommand {
        let mut command = ProcessCommand::new(binary("buildbroker"));
        command
            .env("BUILDBROKER_RUNTIME_DIR", &self.runtime)
            .env_remove("BUILDBROKER_JOBS")
            .env("HOME", self.root.path())
            .env("XDG_DATA_HOME", self.root.path().join("data"));
        command
    }

    /// Creates an assertion-enabled command for the isolated service.
    pub(crate) fn command(&self) -> Command {
        let mut command = Command::from(self.process());
        command.timeout(Duration::from_secs(25));
        command
    }

    /// Starts the daemon with the given capacity and returns its environment output.
    pub(crate) fn start(&self, jobs: &str) -> String {
        let output = self
            .command()
            .args(["start", "-j", jobs])
            .assert()
            .success()
            .stderr("")
            .get_output()
            .stdout
            .clone();
        String::from_utf8(output).unwrap()
    }

    /// Reads active, waiting, and draining state from the test daemon.
    pub(crate) fn status(&self) -> String {
        let output =
            self.command().arg("status").assert().success().stderr("").get_output().stdout.clone();
        String::from_utf8(output).unwrap()
    }
}

impl Drop for Service {
    /// Stops the test daemon before its temporary directory is removed.
    fn drop(&mut self) {
        let _ = self.command().arg("stop").output();
    }
}
