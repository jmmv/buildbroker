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

//! Shared-budget execution with OS-string argument forwarding.

use crate::{execution_admission, inherited, wrapper_paths};
use anyhow::{Context, Result, bail, ensure};
use std::env;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Recognizes the managed wrapper directory, including equivalent filesystem paths.
fn managed(path: &Path, bin: &Path) -> bool {
    path == bin
        || fs::canonicalize(path)
            .ok()
            .zip(fs::canonicalize(bin).ok())
            .is_some_and(|(path, bin)| path == bin)
}

/// Finds the real executable while skipping managed wrapper directories.
fn resolve(name: &OsStr) -> Result<PathBuf> {
    let bin = wrapper_paths::directory()?.join("bin");
    let path = Path::new(name);
    if path.components().count() > 1 || path.is_absolute() {
        let resolved = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        ensure!(
            !resolved.parent().is_some_and(|parent| managed(parent, &bin)),
            "cannot execute a managed wrapper through run"
        );
        return Ok(path.to_path_buf());
    }
    let directories: Vec<_> = env::split_paths(&env::var_os("PATH").unwrap_or_default())
        .map(|p| if p.as_os_str().is_empty() { PathBuf::from(".") } else { p })
        .collect();
    let start = directories.iter().position(|p| managed(p, &bin)).map_or(0, |i| i + 1);
    for directory in &directories[start..] {
        if managed(directory, &bin) {
            continue;
        }
        let candidate = directory.join(name);
        let resolved = fs::canonicalize(&candidate).unwrap_or_else(|_| candidate.clone());
        if resolved.parent().is_some_and(|parent| managed(parent, &bin)) {
            continue;
        }
        if fs::metadata(&candidate)
            .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        {
            return Ok(candidate);
        }
    }
    bail!("cannot find real command {} in PATH", name.to_string_lossy())
}

/// Replaces the process with a command using inherited or newly acquired job capacity.
pub fn execute(name: OsString, arguments: impl Iterator<Item = OsString>) -> Result<()> {
    let inherited = inherited::import()?;
    let executable = resolve(&name)?;
    let mut command = Command::new(executable);
    command.arg0(name).args(arguments);
    if let Some(client) = inherited {
        inherited::configure(&client, &mut command);
        return Err(command.exec()).context("cannot execute command");
    }
    let allocation = execution_admission::acquire(&env::current_exe()?)?;
    let mut flags = OsString::from("-j --jobserver-auth=fifo:");
    flags.push(&allocation.fifo);
    inherited::flags(&mut command, &flags);
    Err(command.exec()).context("cannot execute command")
}
