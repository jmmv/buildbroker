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
const HELP: &str = r#"Usage: buildbroker command [arg...]

Commands:
    add-wrapper         add a managed command wrapper
    help                show command-line usage information
    list-wrappers       list managed command wrappers
    print-env           print shell environment assignments
    remove-wrapper      remove a managed command wrapper
    run                 run a command through the shared job budget
    serve               run the per-user buildbroker in the foreground
    start               start the per-user buildbroker
    stats               show daemon statistics
    status              inspect the per-user buildbroker
    stop                stop the per-user buildbroker
    version             show version information

Report bugs to: https://github.com/jmmv/buildbroker/issues
BuildBroker home page: https://github.com/jmmv/buildbroker
"#;

#[test]
fn test_help() {
    let (mut command, directory) = buildbroker();
    command.arg("help").assert().code(0).stdout(HELP).stderr("");
    assert_eq!(0, fs::read_dir(directory.path()).unwrap().count());
}

#[test]
fn test_version() {
    let (mut command, directory) = buildbroker();
    command
        .arg("version")
        .assert()
        .code(0)
        .stdout(format!("BuildBroker {}\nCopyright 2026 Julio Merino\n", env!("CARGO_PKG_VERSION")))
        .stderr("");
    assert_eq!(0, fs::read_dir(directory.path()).unwrap().count());
}

#[test]
fn test_empty_arguments() {
    let (mut command, directory) = buildbroker();
    command.assert().code(2).stdout("").stderr(
        "Usage error: No command provided\n\
        Type `buildbroker help` or `man 1 buildbroker` for more information\n",
    );
    assert_eq!(0, fs::read_dir(directory.path()).unwrap().count());
}

#[test]
fn test_unknown_command() {
    let (mut command, _directory) = buildbroker();
    command.arg("unknown").assert().code(2).stdout("").stderr(
        "Usage error: Unknown command `unknown`\n\
        Type `buildbroker help` or `man 1 buildbroker` for more information\n",
    );
}

#[test]
fn test_invalid_option() {
    let (mut command, _directory) = buildbroker();
    command.args(["start", "--invalid"]).assert().code(2).stdout("").stderr(
        "Usage error: Unrecognized option: 'invalid'\n\
        Type `buildbroker help` or `man 1 buildbroker` for more information\n",
    );
}

#[test]
fn test_run_missing_command() {
    for arguments in [&["run"][..], &["run", "--"][..]] {
        let (mut command, _directory) = buildbroker();
        command.args(arguments).assert().code(2).stdout("").stderr(
            "Usage error: Required argument `COMMAND` not provided\n\
            Type `buildbroker help` or `man 1 buildbroker` for more information\n",
        );
    }
}

#[test]
fn test_help_unknown_command() {
    let (mut command, _directory) = buildbroker();
    command.args(["help", "--invalid"]).assert().code(2).stdout("").stderr(
        "Usage error: Unknown command `--invalid`\n\
        Type `buildbroker help` or `man 1 buildbroker` for more information\n",
    );
}
