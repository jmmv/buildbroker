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

//! Daemon startup and shutdown under stable lifecycle ownership.

use crate::{
    client, locks,
    protocol::{Request, Response, receive_when_ready, send},
    runtime::Paths,
};
use crate::{daemon, pool::Pool};
use anyhow::{Context, Result, ensure};
use daemonize::{Daemonize, Outcome};
use env_logger::{Builder, Env, WriteStyle};
use fs2::FileExt;
use log::error;
use std::thread;
use std::time::{Duration, Instant};

/// Checks whether a running daemon can satisfy the requested capacity.
fn check_existing(response: Response, requested: Option<usize>) -> Result<()> {
    let Response::Status { draining, jobs, .. } = response else {
        anyhow::bail!("unexpected daemon status")
    };
    ensure!(!draining, "buildbroker is draining; wait for stop to finish");
    ensure!(
        requested.is_none_or(|requested| requested == jobs),
        "running buildbroker has {jobs} jobs; stop it before changing capacity"
    );
    Ok(())
}

/// Serializes startup and runs the daemon in the selected foreground or detached mode.
fn launch(paths: &Paths, requested: Option<usize>, foreground: bool) -> Result<()> {
    let lifecycle = locks::lifecycle(paths)?;
    if let Some(response) = client::status(paths)? {
        ensure!(!foreground, "buildbroker is already running; stop it before serving");
        return check_existing(response, requested);
    }
    let participants = locks::private_file(paths, "participants.lock", false)?;
    participants.try_lock_exclusive().context(
        "previous builds are still running; let them finish before restarting the buildbroker",
    )?;
    let owner = locks::private_file(paths, "daemon.lock", false)?;
    owner.try_lock_exclusive().context("daemon still owns its resources; retry after shutdown")?;
    let jobs =
        requested.map(Ok).unwrap_or_else(|| thread::available_parallelism().map(usize::from))?;
    let pool = Pool::create(paths, jobs)?;
    let listener = daemon::listen(paths)?;
    if foreground {
        nix::sys::stat::umask(nix::sys::stat::Mode::from_bits_truncate(0o077));
        drop(participants);
        drop(lifecycle);
        return daemon::run(paths, listener, owner, pool);
    }
    let log = locks::private_file(paths, "daemon.log", true)?;
    match Daemonize::new()
        .working_directory(&paths.directory)
        .umask(0o077)
        .stdout(log.try_clone()?)
        .stderr(log)
        .execute()
    {
        Outcome::Child(result) => {
            Builder::from_env(Env::default().default_filter_or("info"))
                .write_style(WriteStyle::Never)
                .init();
            // flock ownership follows the open file description across fork.  Drop this copy
            // rather than unlocking it, so the parent keeps serializing startup readiness.
            drop(lifecycle);
            drop(participants);
            let outcome = result
                .context("cannot daemonize buildbroker")
                .and_then(|_| daemon::run(paths, listener, owner, pool));
            if let Err(error) = &outcome {
                error!("{error:#}");
            }
            std::process::exit(if outcome.is_ok() { 0 } else { 1 });
        }

        Outcome::Parent(result) => {
            let parent = result.context("cannot daemonize buildbroker")?;
            ensure!(parent.first_child_exit_code == 0, "daemonization failed; inspect daemon.log");
            drop(listener);
            drop(owner);
            drop(participants);
            drop(pool);
            let deadline = Instant::now() + Duration::from_secs(10);
            loop {
                if let Some(response) = client::status(paths)? {
                    check_existing(response, requested)?;
                    return Ok(());
                }
                ensure!(
                    Instant::now() < deadline,
                    "daemon did not become ready; inspect {}",
                    paths.directory.join("daemon.log").display()
                );
                thread::sleep(Duration::from_millis(10));
            }
        }
    }
}

/// Stops the daemon associated with the given runtime paths.
pub fn stop(paths: &Paths) -> Result<()> {
    let _lifecycle = locks::lifecycle(paths)?;
    let mut stream = client::connect(paths)?.context("buildbroker is not running")?;
    send(&mut stream, Request::Stop)?;
    ensure!(
        matches!(receive_when_ready(&mut stream)?, Response::Stopped),
        "unexpected stop response"
    );
    let owner = locks::private_file(paths, "daemon.lock", false)?;
    locks::exclusive(&owner).context("daemon did not finish shutdown")?;
    ensure!(!paths.socket().exists(), "daemon left its control socket behind");
    Ok(())
}

/// Runs the daemon in the foreground with the requested capacity.
pub fn serve(paths: &Paths, requested: Option<usize>) -> Result<()> {
    launch(paths, requested, true)
}
/// Starts the daemon in the background with the requested capacity.
pub fn start(paths: &Paths, requested: Option<usize>) -> Result<()> {
    launch(paths, requested, false)
}
