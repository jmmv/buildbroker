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

//! Native FIFO tokens, opened independently from clients' file descriptions.

use crate::runtime::Paths;
use anyhow::{Context, Result, ensure};
use nix::fcntl::OFlag;
use nix::libc;
use nix::sys::stat::Mode;
use nix::unistd::mkfifo;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{FileTypeExt, MetadataExt, OpenOptionsExt};
use std::path::PathBuf;

/// FIFO-backed shared job tokens and the configured capacity.
pub(crate) struct Pool {
    /// Open FIFO descriptor used to inspect and transfer tokens.
    file: File,
    /// Path of the shared jobserver FIFO.
    pub(crate) fifo: PathBuf,
    /// Configured maximum number of simultaneous jobs.
    pub(crate) jobs: usize,
}

impl Pool {
    /// Observes the number of available bytes without consuming tokens.
    #[allow(unsafe_code)]
    pub(crate) fn available(&self) -> Result<usize> {
        let mut bytes: libc::c_int = 0;
        // SAFETY: FIONREAD on supported Unix-like systems writes one c_int through a valid pointer.
        // It observes queued FIFO bytes without consuming tokens or changing descriptor flags.
        if unsafe { libc::ioctl(self.file.as_raw_fd(), libc::FIONREAD, &mut bytes) } == -1 {
            return Err(io::Error::last_os_error()).context("cannot observe available FIFO tokens");
        }
        bytes.try_into().context("FIFO reported a negative token count")
    }

    /// Creates and fills a private FIFO with the configured number of tokens.
    pub(crate) fn create(paths: &Paths, jobs: usize) -> Result<Self> {
        let fifo = paths.directory.join("tokens");
        match fs::symlink_metadata(&fifo) {
            Ok(metadata) => {
                ensure!(
                    metadata.file_type().is_fifo()
                        && metadata.uid() == fs::metadata(&paths.directory)?.uid(),
                    "refusing to replace an unrelated token FIFO path"
                );
                fs::remove_file(&fifo)?;
            }

            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
        mkfifo(&fifo, Mode::S_IRUSR | Mode::S_IWUSR)?;
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags((OFlag::O_NOFOLLOW | OFlag::O_NONBLOCK).bits())
            .open(&fifo)?;
        for _ in 0..jobs {
            if let Err(error) = file.write_all(b"+") {
                drop(file);
                fs::remove_file(&fifo)?;
                return Err(error).context("requested jobs exceed FIFO capacity");
            }
        }
        Ok(Self { file, fifo, jobs })
    }

    /// Repairs capacity only after all admitted users have released their leases.
    pub(crate) fn reconcile(&mut self) -> Result<()> {
        if self.available()? == self.jobs {
            return Ok(());
        }
        let mut bytes = [0; 4096];
        loop {
            match self.file.read(&mut bytes) {
                Ok(0) => anyhow::bail!("token FIFO closed during reconciliation"),
                Ok(_) => {}
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                Err(error) => return Err(error.into()),
            }
        }
        for _ in 0..self.jobs {
            self.put(b'+')?;
        }
        Ok(())
    }

    /// Attempts to reserve one token without blocking.
    pub(crate) fn take(&mut self) -> io::Result<Option<u8>> {
        let mut token = [0];
        match self.file.read(&mut token) {
            Ok(1) => Ok(Some(token[0])),
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => Ok(None),
            Err(error) => Err(error),
            _ => Err(io::Error::new(io::ErrorKind::UnexpectedEof, "token FIFO closed")),
        }
    }

    /// Returns the exact reserved token byte to the pool.
    pub(crate) fn put(&mut self, token: u8) -> io::Result<()> {
        self.file.write_all(&[token])
    }
}

/// Unit tests for this module.
#[cfg(test)]
mod tests {
    use super::Pool;
    use crate::runtime::Paths;
    use std::os::unix::fs::MetadataExt;
    use tempfile::tempdir;

    #[test]
    fn test_reconcile_capacity_and_identity() {
        let root = tempdir().unwrap();
        let paths = Paths::prepare(root.path().join("runtime")).unwrap();
        let mut pool = Pool::create(&paths, 3).unwrap();
        let inode = pool.file.metadata().unwrap().ino();
        for count in [3, 2, 0, 5] {
            while pool.take().unwrap().is_some() {}
            for _ in 0..count {
                pool.put(b'x').unwrap();
            }
            pool.reconcile().unwrap();
            pool.reconcile().unwrap();
            assert_eq!(3, pool.available().unwrap());
            assert_eq!(inode, std::fs::metadata(&pool.fifo).unwrap().ino());
            assert_eq!(Some(if count == 3 { b'x' } else { b'+' }), pool.take().unwrap());
        }
    }
}
