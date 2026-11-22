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

//! Native protocol and subprocess fixtures.

use crate::common::service::{ChildGuard, Service, binary, wait};

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Output, Stdio};
use std::sync::OnceLock;
use tempfile::{TempDir, tempdir};

pub(crate) trait BoundedCommand {
    /// Collects child output with a deadline to prevent a hung test.
    fn bounded_output(&mut self) -> Output;
    /// Waits for child termination with a deadline.
    fn bounded_status(&mut self) -> ExitStatus {
        self.bounded_output().status
    }
}

impl BoundedCommand for Command {
    /// Collects child output with a deadline to prevent a hung test.
    fn bounded_output(&mut self) -> Output {
        let mut child =
            ChildGuard(self.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap());
        wait(|| child.0.try_wait().unwrap().is_some());
        let status = child.0.wait().unwrap();
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        child.0.stdout.take().unwrap().read_to_end(&mut stdout).unwrap();
        child.0.stderr.take().unwrap().read_to_end(&mut stderr).unwrap();
        Output { status, stdout, stderr }
    }
}

/// Installs a managed wrapper in the test service's data directory.
pub(crate) fn wrapper(service: &Service) -> Command {
    {
        let mut command = wrapper_at(service, &binary("buildbroker"));
        command.arg("run");
        command
    }
}

/// Installs a test wrapper at the selected path.
pub(crate) fn wrapper_at(service: &Service, path: &Path) -> Command {
    let mut command = Command::new(path);
    command
        .env("BUILDBROKER_RUNTIME_DIR", &service.runtime)
        .env("XDG_DATA_HOME", service.root.path().join("data"))
        .env("BUILDBROKER_JOBS", "2")
        .env_remove("CARGO_MAKEFLAGS")
        .env_remove("MAKEFLAGS")
        .env_remove("MFLAGS");
    command
}

/// Compiles the native jobserver fixture once and returns its path.
pub(crate) fn fixture() -> PathBuf {
    /// Caches the compiled native jobserver test executable.
    static FIXTURE: OnceLock<(TempDir, PathBuf)> = OnceLock::new();
    FIXTURE
        .get_or_init(|| {
            let root = tempdir().unwrap();
            let executable = root.path().join("fixture");
            let status = Command::new("rustc")
                .args(["--edition=2024", "-o"])
                .arg(&executable)
                .arg(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/native.rs"))
                .status()
                .unwrap();
            assert!(status.success());
            (root, executable)
        })
        .1
        .clone()
}

/// Waits until the fixture reports that it holds its requested tokens.
pub(crate) fn held(service: &Service, name: &str) -> ChildGuard {
    ChildGuard(
        wrapper(service)
            .arg(fixture())
            .arg("hold")
            .arg(service.root.path().join(name))
            .stdin(Stdio::null())
            .spawn()
            .unwrap(),
    )
}

/// Waits until the fixture publishes its readiness marker.
pub(crate) fn ready(service: &Service, name: &str) {
    wait(|| service.root.path().join(format!("{name}.ready")).exists());
}

/// Creates the marker allowing a held fixture to finish.
pub(crate) fn release(service: &Service, name: &str) {
    fs::write(service.root.path().join(format!("{name}.release")), "").unwrap();
}
