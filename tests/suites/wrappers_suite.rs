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

//! Managed scripts and real-command discovery.

use crate::common::service::{Service, binary};
use std::fs::{self, Permissions};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::process::Command;

/// Writes an executable shell script at the selected path.
fn script(path: &std::path::Path, text: &str) {
    fs::write(path, text).unwrap();
    fs::set_permissions(path, Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn test_add_wrapper_path_warning() {
    let service = Service::new();
    service
        .command()
        .env("RUST_LOG", "warn")
        .env("PATH", service.root.path().join("data/buildbroker/bin-other"))
        .args(["add-wrapper", "cc"])
        .assert()
        .success()
        .stderr(
            "buildbroker: WARN: The wrappers directory is not yet in the PATH; see buildbroker(1) for how to fix it\n",
        );

    let bin = service.root.path().join("data/buildbroker/bin");
    let path = std::env::join_paths([service.root.path(), &bin]).unwrap();
    service.command().env("PATH", path).args(["add-wrapper", "cc"]).assert().success().stderr("");
}

#[test]
fn test_management_and_validation() {
    let service = Service::new();
    service.command().arg("list-wrappers").assert().success().stdout("");
    for name in ["cc", "cargo", "cc"] {
        service.command().args(["add-wrapper", name]).assert().success();
    }
    service.command().arg("list-wrappers").assert().success().stdout("cargo\ncc\n");
    let bin = service.root.path().join("data/buildbroker/bin");
    assert_eq!(
        "#! /bin/sh\nexec buildbroker run cc \"${@}\"\n",
        fs::read_to_string(bin.join("cc")).unwrap()
    );
    assert_eq!(0o755, fs::metadata(bin.join("cc")).unwrap().permissions().mode() & 0o777);
    for name in ["../bad", "bad name", "-option", "buildbroker", "buildbroker-wrapper"] {
        service.command().args(["add-wrapper", name]).assert().code(2);
    }
    service.command().args(["remove-wrapper", "../bad"]).assert().code(2).stdout("").stderr(
        "Usage error: Invalid wrapper basename: ../bad\n\
        Type `buildbroker help` or `man 1 buildbroker` for more information\n",
    );
    for _ in 0..2 {
        service.command().args(["remove-wrapper", "cc"]).assert().success();
    }
    symlink("cargo", bin.join("cc")).unwrap();
    service.command().arg("list-wrappers").assert().code(1);
    service.command().args(["add-wrapper", "cc"]).assert().code(1);
    service.command().args(["remove-wrapper", "cc"]).assert().code(1);
    assert!(!service.runtime.exists());
}

#[test]
fn test_management_concurrent() {
    let service = Service::new();
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| {
                for _ in 0..8 {
                    service.command().args(["add-wrapper", "cc"]).assert().success();
                    service.command().arg("list-wrappers").assert().success();
                    service.command().args(["remove-wrapper", "cc"]).assert().success();
                }
            });
        }
    });
    service.command().arg("list-wrappers").assert().success().stdout("");
}

#[test]
fn test_scripts_path_order_duplicates_and_explicit_invocation() {
    let service = Service::new();
    service.command().args(["add-wrapper", "tool"]).assert().success();
    let bin = service.root.path().join("data/buildbroker/bin");
    let before = service.root.path().join("before");
    let after = service.root.path().join("after");
    let alias = service.root.path().join("alias");
    for dir in [&before, &after] {
        fs::create_dir(dir).unwrap();
    }
    symlink(&bin, &alias).unwrap();
    script(&before.join("tool"), "#!/bin/sh\nprintf before");
    script(&after.join("tool"), "#!/bin/sh\nprintf '%s' \"$1\"");
    let management = binary("buildbroker").parent().unwrap().to_path_buf();
    let path = std::env::join_paths([&before, &bin, &alias, &after, &management]).unwrap();
    service
        .command()
        .env("PATH", &path)
        .args(["run", "tool", "after"])
        .assert()
        .success()
        .stdout("after");
    let output = Command::new(bin.join("tool"))
        .env("PATH", &path)
        .env("XDG_DATA_HOME", service.root.path().join("data"))
        .env("BUILDBROKER_RUNTIME_DIR", &service.runtime)
        .arg("argument with spaces")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(b"argument with spaces", output.stdout.as_slice());
    let path = std::env::join_paths([&after, &management]).unwrap();
    let output = Command::new(bin.join("tool"))
        .env("PATH", path)
        .env("XDG_DATA_HOME", service.root.path().join("data"))
        .env("BUILDBROKER_RUNTIME_DIR", &service.runtime)
        .arg("explicit")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(b"explicit", output.stdout.as_slice());
    service.command().arg("run").arg(bin.join("tool")).assert().code(125);
    service.command().env("PATH", &bin).args(["run", "tool"]).assert().code(125);
}

#[test]
fn test_directory_safety() {
    let service = Service::new();
    service.command().args(["add-wrapper", "cc"]).assert().success();
    let root = service.root.path().join("data/buildbroker");
    fs::set_permissions(&root, Permissions::from_mode(0o777)).unwrap();
    service.command().args(["add-wrapper", "cargo"]).assert().code(1);
    fs::set_permissions(&root, Permissions::from_mode(0o700)).unwrap();
    fs::remove_dir_all(root.join("bin")).unwrap();
    let other = service.root.path().join("other");
    fs::create_dir(&other).unwrap();
    symlink(other, root.join("bin")).unwrap();
    service.command().args(["add-wrapper", "cargo"]).assert().code(1);
}

#[test]
fn test_nested_scripts_reuse_capacity_one() {
    let service = Service::new();
    service.start("1");
    for name in ["outer", "inner"] {
        service.command().args(["add-wrapper", name]).assert().success();
    }
    let real = service.root.path().join("real");
    fs::create_dir(&real).unwrap();
    script(&real.join("outer"), "#!/bin/sh\nexec inner \"$@\"");
    script(&real.join("inner"), "#!/bin/sh\nprintf '%s' \"$1\"");
    let bin = service.root.path().join("data/buildbroker/bin");
    let management = binary("buildbroker").parent().unwrap().to_path_buf();
    let path = std::env::join_paths([&bin, &real, &management]).unwrap();
    let mut command = service.command();
    command.env("PATH", path).args(["run", "outer", "nested"]).assert().success().stdout("nested");
}
