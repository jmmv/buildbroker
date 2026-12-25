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

//! Import native allocations before opening unrelated descriptors.

use anyhow::{Result, bail, ensure};
use jobserver::Client;
use std::env;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::FileTypeExt;
use std::process::Command;

/// Environment variables inspected in native jobserver precedence order.
pub(crate) const FLAG_VARIABLES: [&str; 3] = ["CARGO_MAKEFLAGS", "MAKEFLAGS", "MFLAGS"];

/// This must be the first operation that can open descriptors in run.
#[allow(unsafe_code)]
pub(crate) fn import() -> Result<Option<Client>> {
    // SAFETY: run::execute calls this before runtime discovery, resolution, or other I/O.
    // The upstream implementation validates pipe descriptors and duplicates them for ownership.
    let inherited = unsafe { Client::from_env_ext(true) };
    match inherited.client {
        Ok(client) => {
            if let Some((_, flags)) = inherited.var {
                let flags = flags.to_string_lossy();
                let authentication = ["--jobserver-auth=", "--jobserver-fds="]
                    .iter()
                    .find_map(|prefix| flags.rsplit_once(prefix).map(|(_, auth)| auth))
                    .and_then(|auth| auth.split(' ').next());
                if let Some(path) = authentication.and_then(|auth| auth.strip_prefix("fifo:")) {
                    ensure!(
                        fs::metadata(path)?.file_type().is_fifo(),
                        "inherited jobserver path is not a FIFO"
                    );
                }
            }
            Ok(Some(client))
        }

        Err(error) => {
            if let Some((variable, flags)) = inherited.var
                && flags.to_string_lossy().contains("--jobserver-")
            {
                bail!("invalid inherited jobserver in {variable:?}: {error}");
            }
            Ok(None)
        }
    }
}

/// Sets all native jobserver flag variables to the selected authentication.
pub(crate) fn flags(command: &mut Command, authentication: &OsStr) {
    for name in FLAG_VARIABLES {
        let flags = append_before_separator(env::var_os(name).unwrap_or_default(), authentication);
        command.env(name, flags);
    }
}

/// Appends jobserver flags before GNU Make's variable-assignment separator.
fn append_before_separator(flags: OsString, additional: &OsStr) -> OsString {
    let bytes = flags.as_os_str().as_bytes();
    let separator = bytes.windows(2).enumerate().find_map(|(index, _)| {
        if bytes[index..].starts_with(b"--")
            && (index == 0 || bytes[index - 1].is_ascii_whitespace())
            && (index + 2 == bytes.len() || bytes[index + 2].is_ascii_whitespace())
        {
            Some(index)
        } else {
            None
        }
    });
    let prefix_end = separator.unwrap_or(bytes.len());
    let mut prefix = bytes[..prefix_end].to_vec();
    while prefix.last().is_some_and(u8::is_ascii_whitespace) {
        prefix.pop();
    }

    let mut result = Vec::with_capacity(bytes.len() + additional.as_bytes().len() + 1);
    result.extend_from_slice(&prefix);
    if !prefix.is_empty() {
        result.push(b' ');
    }
    result.extend_from_slice(additional.as_bytes());
    if let Some(separator) = separator {
        result.push(b' ');
        result.extend_from_slice(&bytes[separator..]);
    }
    OsString::from_vec(result)
}

/// Makes inherited jobserver descriptors available to the child process.
pub(crate) fn configure(client: &Client, command: &mut Command) {
    client.configure(command);
    let authentication: OsString = command
        .get_envs()
        .find_map(|(name, value)| {
            (name == "CARGO_MAKEFLAGS").then(|| value.unwrap().to_os_string())
        })
        .unwrap();
    flags(command, &authentication);
}

#[cfg(test)]
mod tests {
    use super::append_before_separator;
    use std::ffi::{OsStr, OsString};

    #[test]
    fn test_append_before_make_variable_assignments() {
        let actual = append_before_separator(
            OsString::from("--keep-going -- USER_FLAG=value"),
            OsStr::new("-j --jobserver-auth=fifo:/run/tokens"),
        );

        assert_eq!(
            OsStr::new("--keep-going -j --jobserver-auth=fifo:/run/tokens -- USER_FLAG=value"),
            actual.as_os_str()
        );
    }

    #[test]
    fn test_append_without_make_variable_assignments() {
        let actual = append_before_separator(
            OsString::from("--keep-going"),
            OsStr::new("-j --jobserver-auth=fifo:/run/tokens"),
        );

        assert_eq!(
            OsStr::new("--keep-going -j --jobserver-auth=fifo:/run/tokens"),
            actual.as_os_str()
        );
    }
}
