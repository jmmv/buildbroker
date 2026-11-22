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

//! Standalone native-token and process-behavior fixture.

use std::env;
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::path::Path;
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

/// Holds native jobserver tokens until a release marker appears.
fn hold(path: &Path) {
    fs::write(path.with_extension("ready"), std::process::id().to_string()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    while !path.with_extension("release").exists() {
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(5));
    }
}

/// Runs the requested native jobserver fixture operation.
fn main() {
    let mut args = env::args_os().skip(1);
    match args.next().unwrap().to_str().unwrap() {
        "arg0" => {
            for argument in env::args_os().take(1).chain(args) {
                io::stdout().write_all(argument.as_encoded_bytes()).unwrap();
                io::stdout().write_all(b"\n").unwrap();
            }
        }

        "hold" => hold(Path::new(&args.next().unwrap())),
        "native" | "lose" => {
            let lose = env::args().nth(1).unwrap() == "lose";
            let flags = env::var("CARGO_MAKEFLAGS").unwrap();
            let path =
                flags.rsplit_once("--jobserver-auth=fifo:").unwrap().1.split(' ').next().unwrap();
            let mut fifo = OpenOptions::new().read(true).write(true).open(path).unwrap();
            let mut byte = [0];
            fifo.read_exact(&mut byte).unwrap();
            hold(Path::new(&args.next().unwrap()));
            if !lose {
                fifo.write_all(&byte).unwrap();
            }
        }

        "forward" => {
            for argument in args {
                io::stdout().write_all(argument.as_encoded_bytes()).unwrap();
                io::stdout().write_all(b"\0").unwrap();
            }
            println!("cwd={}", env::current_dir().unwrap().display());
            println!("env={}", env::var("FIXTURE_VALUE").unwrap());
            for name in ["CARGO_MAKEFLAGS", "MAKEFLAGS", "MFLAGS"] {
                println!("{name}={}", env::var(name).unwrap());
            }
            let mut stdin = Vec::new();
            io::stdin().read_to_end(&mut stdin).unwrap();
            io::stdout().write_all(&stdin).unwrap();
            eprintln!("fixture stderr");
        }

        "nested" => {
            let status = Command::new(args.next().unwrap()).args(args).status().unwrap();
            std::process::exit(status.code().unwrap_or(99));
        }

        "nested-gated" => {
            hold(Path::new(&args.next().unwrap()));
            let status = Command::new(args.next().unwrap()).args(args).status().unwrap();
            std::process::exit(status.code().unwrap_or(99));
        }

        "descendant" => {
            Command::new(env::current_exe().unwrap()).arg("hold").args(args).spawn().unwrap();
        }

        "exit" => std::process::exit(args.next().unwrap().to_str().unwrap().parse().unwrap()),
        _ => panic!("unknown fixture mode"),
    }
}
