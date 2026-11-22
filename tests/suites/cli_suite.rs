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

//! Top-level CLI contracts.

use crate::common::buildbroker;
use std::fs;

/// Expected command-line help for the commands available in this revision.
const HELP: &str = r#"Usage: buildbroker [options]

Options:
    -h, --help          show command-line usage information and exit
        --version       show version information and exit

Commands:
    help                show command-line usage information
    version             show version information

Report bugs to: https://github.com/jmmv/buildbroker/issues
BuildBroker home page: https://github.com/jmmv/buildbroker
"#;

#[test]
fn test_help() {
    for argument in ["help", "--help", "-h"] {
        let (mut command, directory) = buildbroker();
        command.arg(argument).assert().code(0).stdout(HELP).stderr("");
        assert_eq!(0, fs::read_dir(directory.path()).unwrap().count());
    }
}

#[test]
fn test_version() {
    for argument in ["version", "--version"] {
        let (mut command, directory) = buildbroker();
        command
            .arg(argument)
            .assert()
            .code(0)
            .stdout(format!(
                "BuildBroker {}\nCopyright 2026 Julio Merino\n",
                env!("CARGO_PKG_VERSION")
            ))
            .stderr("");
        assert_eq!(0, fs::read_dir(directory.path()).unwrap().count());
    }
}

#[test]
fn test_empty_arguments() {
    let (mut command, directory) = buildbroker();
    command.assert().code(0).stdout("").stderr("");
    assert_eq!(0, fs::read_dir(directory.path()).unwrap().count());
}

#[test]
fn test_unknown_command() {
    let (mut command, _directory) = buildbroker();
    command.arg("unknown").assert().code(2).stdout("").stderr(
        "Usage error: Too many arguments\n\
            Type `buildbroker --help` or `man 1 buildbroker` for more information\n",
    );
}

#[test]
fn test_invalid_option() {
    let (mut command, _directory) = buildbroker();
    command.arg("--invalid").assert().code(2).stdout("").stderr(
        "Usage error: Unrecognized option: 'invalid'\n\
            Type `buildbroker --help` or `man 1 buildbroker` for more information\n",
    );
}

#[test]
fn test_command_extra_arguments() {
    for command_name in ["help", "version"] {
        let (mut command, _directory) = buildbroker();
        command.args([command_name, "--invalid"]).assert().code(2).stdout("").stderr(format!(
            "Usage error: {command_name:?} does not accept arguments\n\
                Type `buildbroker help` or `man 1 buildbroker` for more information\n"
        ));
    }
}
