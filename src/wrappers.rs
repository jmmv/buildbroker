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

//! Atomic shell-script installation in a locked per-user directory.

use crate::{locks, runtime::Paths, wrapper_paths};
use anyhow::{Context, Result, ensure};
use nix::unistd::Uid;
use std::fs::{self, DirBuilder, File, Metadata, Permissions};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use tempfile::NamedTempFile;

/// Reads metadata without following symlinks, treating absent entries separately.
fn metadata(path: &Path) -> Result<Option<Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => Ok(Some(metadata)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).with_context(|| format!("cannot inspect {}", path.display())),
    }
}

/// Validates a wrapper directory, optionally creating it with private permissions.
fn directory(path: &Path, create: bool) -> Result<bool> {
    if create {
        DirBuilder::new().recursive(true).mode(0o700).create(path)?;
    }
    let Some(metadata) = metadata(path)? else { return Ok(false) };
    ensure!(
        metadata.is_dir()
            && metadata.uid() == Uid::current().as_raw()
            && metadata.mode() & 0o022 == 0,
        "{} must be a real directory owned by you without group/other write access",
        path.display()
    );
    Ok(true)
}

/// Managed wrapper directory protected by an exclusive lock.
struct Store {
    /// Directory containing managed wrapper scripts.
    root: PathBuf,
    /// Exclusive lock serializing wrapper directory updates.
    _lock: File,
}

impl Store {
    /// Locks and validates the managed wrapper store, optionally creating it.
    fn open(create: bool) -> Result<Option<Self>> {
        let root = wrapper_paths::directory()?;
        if !directory(&root, create)? {
            return Ok(None);
        }
        let lock = locks::private_file(&Paths { directory: root.clone() }, "wrappers.lock", false)?;
        locks::exclusive(&lock).context("cannot lock managed wrappers")?;
        Ok(Some(Self { root, _lock: lock }))
    }

    /// Lists validated wrapper basenames in sorted order.
    fn names(&self) -> Result<Vec<String>> {
        let bin = self.root.join("bin");
        if !directory(&bin, false)? {
            return Ok(Vec::new());
        }
        let mut names = Vec::new();
        for entry in fs::read_dir(&bin)? {
            let entry = entry?;
            let name = entry.file_name();
            let name = name.to_str().context("managed wrapper name must be ASCII")?;
            ensure!(
                wrapper_paths::valid_name(name) && entry.file_type()?.is_file(),
                "unexpected managed wrapper entry: {}",
                entry.path().display()
            );
            names.push(name.to_owned());
        }
        names.sort();
        Ok(names)
    }
}

/// Installs a managed wrapper for the given command basename.
pub fn add(name: &str) -> Result<()> {
    ensure!(wrapper_paths::valid_name(name), "invalid wrapper name");
    let store = Store::open(true)?.unwrap();
    store.names()?;
    let bin = store.root.join("bin");
    directory(&bin, true)?;
    let mut temporary = NamedTempFile::new_in(&store.root)?;
    writeln!(temporary, "#! /bin/sh\nexec buildbroker run {name} \"${{@}}\"")?;
    temporary.as_file().set_permissions(Permissions::from_mode(0o755))?;
    temporary.persist(bin.join(name)).map_err(|error| error.error)?;
    Ok(())
}

/// Lists installed managed wrapper names.
pub fn list() -> Result<Vec<String>> {
    match Store::open(false)? {
        Some(store) => store.names(),
        None => Ok(Vec::new()),
    }
}

/// Removes the managed wrapper for the given command basename.
pub fn remove(name: &str) -> Result<()> {
    ensure!(wrapper_paths::valid_name(name), "invalid wrapper name");
    if let Some(store) = Store::open(false)?
        && store.names()?.iter().any(|entry| entry == name)
    {
        fs::remove_file(store.root.join("bin").join(name))?;
    }
    Ok(())
}
