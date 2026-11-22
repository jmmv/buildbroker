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

//! Application metadata and command-line dispatch.

use getoptsargs::prelude::*;
use std::env;
use std::io::{self, Write};
use std::os::unix::process::CommandExt;
use std::process::Command;

/// Lists built-in commands before custom command registration is available.
fn extra_help(writer: &mut dyn Write) -> io::Result<()> {
    writeln!(writer, "Commands:")?;
    writeln!(writer, "    help                show command-line usage information")?;
    writeln!(writer, "    version             show version information")
}

/// Registers application metadata and additional help text.
fn app_setup(builder: Builder) -> Builder {
    builder
        .copyright("Copyright 2026 Julio Merino")
        .extra_help(extra_help)
        .homepage(env!("CARGO_PKG_REPOSITORY"))
        .bugs("https://github.com/jmmv/buildbroker/issues")
        .manpage("buildbroker", "1")
}

/// Completes an invocation with no command or informational option.
fn app_main(_matches: Matches) -> Result<i32> {
    Ok(0)
}

/// Runs the command-line application and returns its exit status.
fn dispatch() -> i32 {
    let mut args = env::args_os().skip(1);
    if let Some(command) = args.next() {
        let option = if command == "help" {
            Some("--help")
        } else if command == "version" {
            Some("--version")
        } else {
            None
        };
        if let Some(option) = option {
            if args.next().is_some() {
                eprintln!("Usage error: {command:?} does not accept arguments");
                eprintln!("Type `buildbroker help` or `man 1 buildbroker` for more information");
                return 2;
            }
            // getoptsargs enables command mode only after registering a custom command.  Until
            // there is one, use its built-in options through a fresh process: Builder takes Args,
            // so translated arguments cannot be passed directly.
            let error = match env::current_exe() {
                Ok(path) => Command::new(path).arg(option).exec(),
                Err(error) => error,
            };
            eprintln!("buildbroker: cannot execute built-in command: {error}");
            return 1;
        }
    }
    app_setup(Builder::new("BuildBroker", env!("CARGO_PKG_VERSION"), env::args())).run(app_main)
}

/// Runs the application and exits with its command status.
fn main() {
    std::process::exit(dispatch());
}
