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

//! External native allocation and conservative token loss.

use crate::common::native::{BoundedCommand, fixture, held, ready, release, wrapper};
use crate::common::service::{ChildGuard, Service, wait};
use jobserver::Client;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::OpenOptionsExt;

#[test]
fn test_external_inherited_pipe_without_daemon() {
    let service = Service::new();
    let client = Client::new(0).unwrap();
    let mut command = wrapper(&service);
    command.arg(fixture()).args(["exit", "19"]);
    client.configure(&mut command);
    assert_eq!(Some(19), command.bounded_status().code());
    assert!(!service.runtime.exists());
}

#[test]
fn test_invalid_auth_and_non_fifo_auth_fail_closed() {
    let service = Service::new();
    let regular = service.root.path().join("regular");
    fs::write(&regular, "tokens").unwrap();
    for flags in [
        "--jobserver-auth=999999,999998".to_string(),
        "--jobserver-auth=bad".into(),
        format!("--jobserver-auth=fifo:{}", regular.display()),
        format!("--jobserver-fds=fifo:{}", regular.display()),
    ] {
        assert_eq!(
            Some(125),
            wrapper(&service)
                .env("MAKEFLAGS", flags)
                .arg("sh")
                .args(["-c", "exit 0"])
                .bounded_status()
                .code()
        );
    }
    assert!(!service.runtime.exists());
}

#[test]
fn test_native_holders_and_token_loss_reduce_available_capacity() {
    let service = Service::new();
    service.start("3");
    let mut holder = ChildGuard(
        wrapper(&service)
            .env("BUILDBROKER_JOBS", "3")
            .arg(fixture())
            .arg("lose")
            .arg(service.root.path().join("native"))
            .spawn()
            .unwrap(),
    );
    ready(&service, "native");
    let mut other = ChildGuard(
        wrapper(&service)
            .env("BUILDBROKER_JOBS", "3")
            .arg(fixture())
            .arg("hold")
            .arg(service.root.path().join("other"))
            .spawn()
            .unwrap(),
    );
    ready(&service, "other");
    wait(|| service.status().contains("active_builds=2 waiting_builds=0"));
    let mut queued = ChildGuard(
        wrapper(&service)
            .env("BUILDBROKER_JOBS", "3")
            .arg(fixture())
            .arg("hold")
            .arg(service.root.path().join("queued"))
            .spawn()
            .unwrap(),
    );
    wait(|| service.status().contains("waiting_builds=1"));
    release(&service, "native");
    wait(|| holder.0.try_wait().unwrap().is_some());
    ready(&service, "queued");
    wait(|| service.status().contains("active_builds=2 waiting_builds=0"));
    let mut fourth = ChildGuard(
        wrapper(&service)
            .env("BUILDBROKER_JOBS", "3")
            .arg(fixture())
            .arg("hold")
            .arg(service.root.path().join("fourth"))
            .spawn()
            .unwrap(),
    );
    wait(|| service.status().contains("waiting_builds=1"));
    assert!(!service.root.path().join("fourth.ready").exists());
    release(&service, "other");
    ready(&service, "fourth");
    release(&service, "queued");
    release(&service, "fourth");
    wait(|| other.0.try_wait().unwrap().is_some());
    wait(|| queued.0.try_wait().unwrap().is_some());
    wait(|| fourth.0.try_wait().unwrap().is_some());
    wait(|| service.status().contains("active_builds=0 waiting_builds=0"));
    // The final lease closure recovers the token deliberately lost by the native holder.
    let mut fifo = OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(nix::libc::O_NONBLOCK)
        .open(service.runtime.join("tokens"))
        .unwrap();
    let mut bytes = [0; 8];
    assert_eq!(3, fifo.read(&mut bytes).unwrap());
    fifo.write_all(&bytes[..3]).unwrap();
}

#[test]
fn test_native_read_flags_remain_blocking() {
    let service = Service::new();
    let mut active = held(&service, "active");
    ready(&service, "active");
    let file =
        OpenOptions::new().read(true).write(true).open(service.runtime.join("tokens")).unwrap();
    use std::os::fd::AsFd;
    let flags = nix::fcntl::fcntl(file.as_fd(), nix::fcntl::FcntlArg::F_GETFL).unwrap();
    assert_eq!(0, flags & nix::libc::O_NONBLOCK);
    release(&service, "active");
    wait(|| active.0.try_wait().unwrap().is_some());
}

#[test]
fn test_inherited_flags_are_preserved_and_selected_with_native_precedence() {
    let service = Service::new();
    let client = Client::new(0).unwrap();
    let mut command = wrapper(&service);
    command
        .arg(fixture())
        .arg("forward")
        .env("FIXTURE_VALUE", "external")
        .env("MAKEFLAGS", "--keep-going")
        .env("MFLAGS", "--silent");
    client.configure(&mut command);
    let output = command.bounded_output();
    assert!(output.status.success());
    let output = String::from_utf8(output.stdout).unwrap();
    assert!(output.contains("MAKEFLAGS=--keep-going -j --jobserver-fds="));
    assert!(output.contains("MFLAGS=--silent -j --jobserver-fds="));
    assert!(!service.runtime.exists());
}

#[test]
fn test_make_jobserver_flags_precede_variable_assignments() {
    let service = Service::new();
    let makefile = service.root.path().join("Makefile");
    fs::write(&makefile, "all:\n\t@echo make-ok\n").unwrap();

    let output = wrapper(&service)
        .arg("/usr/bin/make")
        .args(["-f", makefile.to_str().unwrap(), "all"])
        .current_dir(service.root.path())
        .env("MAKEFLAGS", "--keep-going -- USER_FLAG=value")
        .bounded_output();

    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert!(String::from_utf8_lossy(&output.stdout).contains("make-ok"));
}
