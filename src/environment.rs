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

//! Shell environment assignments for session initialization.

use crate::wrapper_paths;
use anyhow::Result;
use std::env;
use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

/// Appends one shell-quoted environment assignment, preserving embedded apostrophes.
fn assignment(output: &mut Vec<u8>, name: &str, value: &OsStr) {
    output.extend_from_slice(format!("export {name}='").as_bytes());
    for byte in value.as_bytes() {
        if *byte == b'\'' {
            output.extend_from_slice(b"'\\''");
        } else {
            output.push(*byte);
        }
    }
    output.extend_from_slice(b"'\n");
}

/// Returns shell assignments for the runtime directory and wrapper search path.
pub fn print(runtime: &Path) -> Result<Vec<u8>> {
    let mut output = Vec::new();
    assignment(&mut output, "BUILDBROKER_RUNTIME_DIR", runtime.as_os_str());
    let bin = wrapper_paths::directory()?.join("bin");
    let path = env::var_os("PATH");
    if !path.as_ref().is_some_and(|path| env::split_paths(path).any(|entry| entry == bin)) {
        let mut value = OsString::from(bin);
        if let Some(path) = path {
            value.push(":");
            value.push(path);
        }
        assignment(&mut output, "PATH", &value);
    }
    Ok(output)
}
