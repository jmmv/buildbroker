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

//! Build-script activity recorder for independent Cargo workspaces.

use std::env;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

/// Releases the shared activity-counter lock on scope exit.
struct Lock(
    /// Directory removed to release the activity-counter lock.
    PathBuf,
);
impl Drop for Lock {
    /// Removes the activity-counter lock directory.
    fn drop(&mut self) {
        fs::remove_dir(&self.0).unwrap();
    }
}

/// Acquires the shared activity-counter lock.
fn lock(root: &Path) -> Lock {
    let path = root.join("lock");
    let deadline = Instant::now() + Duration::from_secs(40);
    loop {
        match fs::create_dir(&path) {
            Ok(()) => return Lock(path),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                assert!(Instant::now() < deadline);
                thread::sleep(Duration::from_millis(5));
            }

            Err(error) => panic!("{error}"),
        }
    }
}

/// Updates active build counters while holding the shared lock.
fn change(root: &Path, delta: i32) {
    let _lock = lock(root);
    let count = fs::read_to_string(root.join("count"))
        .unwrap_or_else(|_| "0".into())
        .parse::<i32>()
        .unwrap()
        + delta;
    fs::write(root.join("count"), count.to_string()).unwrap();
    let mut log = OpenOptions::new().create(true).append(true).open(root.join("events")).unwrap();
    writeln!(log, "{count}").unwrap();
}

/// Records build-script overlap while simulating compilation work.
fn main() {
    let root = PathBuf::from(env::var_os("ACTIVITY_ROOT").unwrap());
    let package = env::var("CARGO_PKG_NAME").unwrap();
    change(&root, 1);
    fs::write(root.join(format!("{package}.active")), "").unwrap();
    let deadline = Instant::now() + Duration::from_secs(40);
    while !root.join("release").exists() {
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(5));
    }
    fs::remove_file(root.join(format!("{package}.active"))).unwrap();
    change(&root, -1);
}
