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

//! Session initialization without daemon or filesystem side effects.

use crate::common::buildbroker;
use std::fs::{self, Permissions};
use std::os::unix::fs::PermissionsExt;
use std::process::Command;

#[test]
fn test_print_env_shell_roundtrip_and_idempotence() {
    let (mut command, root) = buildbroker();
    let data = root.path().join("space and '\"$`\\data");
    let runtime = root.path().join("runtime'\"$`\\dir");
    let output = command
        .env("XDG_DATA_HOME", &data)
        .env("BUILDBROKER_RUNTIME_DIR", &runtime)
        .env("PATH", "/bin:/usr/bin")
        .arg("print-env")
        .assert()
        .success()
        .stderr("")
        .get_output()
        .stdout
        .clone();
    let script = String::from_utf8(output).unwrap();
    let output = Command::new("sh")
        .args(["-c", &format!("{script}\nprintf '%s\\n%s' \"$BUILDBROKER_RUNTIME_DIR\" \"$PATH\"")])
        .output()
        .unwrap();
    assert!(output.status.success());
    let path = format!("{}:/bin:/usr/bin", data.join("buildbroker/bin").display());
    assert_eq!(format!("{}\n{path}", runtime.display()).as_bytes(), output.stdout);
    let (mut command, _) = buildbroker();
    command
        .env("XDG_DATA_HOME", &data)
        .env("BUILDBROKER_RUNTIME_DIR", &runtime)
        .env("PATH", path)
        .arg("print-env")
        .assert()
        .success()
        .stdout(script.lines().next().unwrap().to_owned() + "\n");
    assert_eq!(0, fs::read_dir(root.path()).unwrap().count());
}

#[test]
fn test_print_env_xdg_and_unsafe_existing_runtime() {
    let (mut command, root) = buildbroker();
    let xdg = root.path().join("xdg");
    fs::create_dir(&xdg).unwrap();
    fs::set_permissions(&xdg, Permissions::from_mode(0o700)).unwrap();
    command
        .env_remove("BUILDBROKER_RUNTIME_DIR")
        .env("XDG_RUNTIME_DIR", &xdg)
        .arg("print-env")
        .assert()
        .success()
        .stdout(format!(
            "export BUILDBROKER_RUNTIME_DIR='{}'\nexport PATH='{}:{}'\n",
            xdg.join("buildbroker").display(),
            root.path().join("data/buildbroker/bin").display(),
            std::env::var("PATH").unwrap().replace('\'', "'\\''")
        ));
    assert_eq!(0, fs::read_dir(&xdg).unwrap().count());
    fs::write(root.path().join("runtime"), "untouched").unwrap();
    let (mut command, _) = buildbroker();
    command
        .env("BUILDBROKER_RUNTIME_DIR", root.path().join("runtime"))
        .arg("print-env")
        .assert()
        .success();
    assert_eq!("untouched", fs::read_to_string(root.path().join("runtime")).unwrap());
}

#[test]
fn test_print_env_rejects_format() {
    let (mut command, _) = buildbroker();
    command.args(["print-env", "--format=systemd"]).assert().code(2).stdout("");
}
