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

//! Transparent command execution.

use crate::common::native::{BoundedCommand, fixture, wrapper};
use crate::common::service::{ChildGuard, Service, binary, wait};
use std::ffi::OsString;
use std::io::Write;
use std::os::unix::ffi::OsStringExt;
use std::os::unix::process::ExitStatusExt;
use std::process::Stdio;

#[test]
fn test_arguments_environment_cwd_and_streams() {
    let service = Service::new();
    let mut child = ChildGuard(
        wrapper(&service)
            .arg(fixture())
            .arg("forward")
            .arg("--child-option")
            .arg(OsString::from_vec(b"raw\xff".to_vec()))
            .env("FIXTURE_VALUE", "kept")
            .env("MAKEFLAGS", "--keep-going")
            .current_dir(service.root.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    child.0.stdin.take().unwrap().write_all(b"stdin preserved").unwrap();
    wait(|| child.0.try_wait().unwrap().is_some());
    let mut stdout = Vec::new();
    std::io::Read::read_to_end(&mut child.0.stdout.take().unwrap(), &mut stdout).unwrap();
    assert!(stdout.starts_with(b"--child-option\0raw\xff\0"));
    let text = String::from_utf8_lossy(&stdout);
    assert!(text.contains(&format!("cwd={}\n", service.root.path().display())));
    assert!(text.contains("env=kept\n"));
    assert!(text.contains("MAKEFLAGS=--keep-going -j --jobserver-auth=fifo:"));
    assert!(text.ends_with("stdin preserved"));
    let mut stderr = String::new();
    std::io::Read::read_to_string(&mut child.0.stderr.take().unwrap(), &mut stderr).unwrap();
    assert_eq!("fixture stderr\n", stderr);
}

#[test]
fn test_exit_and_signals() {
    let service = Service::new();
    assert_eq!(
        Some(37),
        wrapper(&service).arg(fixture()).args(["exit", "37"]).bounded_status().code()
    );
    let status = wrapper(&service).arg("sh").args(["-c", "kill -TERM $$"]).bounded_status();
    assert_eq!(Some(15), status.signal());
    assert_eq!(Some(2), wrapper(&service).bounded_status().code());
}

#[test]
fn test_nested_capacity_one() {
    let service = Service::new();
    service.start("1");
    let status = wrapper(&service)
        .env("BUILDBROKER_JOBS", "1")
        .arg(fixture())
        .arg("nested")
        .arg(binary("buildbroker"))
        .arg("run")
        .arg(fixture())
        .args(["exit", "0"])
        .bounded_status();
    assert!(status.success());
}
