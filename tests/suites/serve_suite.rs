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

//! Foreground supervision and graceful stop.

use crate::common::service::{ChildGuard, Service};
use buildbroker::{
    client,
    protocol::{Response, receive},
    runtime::Paths,
};
use std::fs;
use std::io::Write;
use std::os::unix::net::UnixStream;
use std::process::Stdio;

#[test]
fn test_serve_owns_pid_streams_and_drains() {
    let service = Service::new();
    let stdout = fs::File::create(service.root.path().join("stdout")).unwrap();
    let stderr = fs::File::create(service.root.path().join("stderr")).unwrap();
    let mut child = ChildGuard(
        service
            .process()
            .args(["serve", "-j", "2"])
            .stdout(stdout)
            .stderr(stderr)
            .stdin(Stdio::null())
            .spawn()
            .unwrap(),
    );
    wait(|| service.runtime.join("control.sock").exists());
    let paths = Paths::prepare(service.runtime.clone()).unwrap();
    assert!(
        matches!(client::status(&paths).unwrap(), Some(Response::Status {pid, jobs: 2, ..}) if pid == child.0.id())
    );
    assert!(!service.runtime.join("daemon.log").exists());
    service.start("2");
    service.command().args(["serve", "-j", "2"]).assert().code(1).stdout("");
    let mut malformed = UnixStream::connect(paths.socket()).unwrap();
    malformed.write_all(b"invalid\n").unwrap();
    assert!(matches!(receive::<Response>(&mut malformed).unwrap(), Response::Error(_)));
    service.command().arg("stop").assert().success();
    assert!(child.0.wait().unwrap().success());
    assert!(!paths.socket().exists());
    assert!(!service.runtime.join("tokens").exists());
    assert_eq!("", fs::read_to_string(service.root.path().join("stdout")).unwrap());
    assert_eq!("", fs::read_to_string(service.root.path().join("stderr")).unwrap());
}

#[test]
fn test_serve_capacity_and_startup_diagnostics() {
    let service = Service::new();
    service.command().args(["serve", "--jobs=0"]).assert().code(2).stdout("").stderr(
        "Usage error: --jobs: jobs must be positive\n\
        Type `buildbroker help` or `man 1 buildbroker` for more information\n",
    );
    service.command().env("BUILDBROKER_JOBS", "invalid").arg("serve").assert().code(1);
    service.start("2");
    service.command().arg("serve").assert().code(1).stdout("");
    service.command().arg("stop").assert().success();
}

/// Polls for foreground-daemon readiness with a bounded deadline.
fn wait(mut ready: impl FnMut() -> bool) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !ready() {
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}
