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

use anyhow::{anyhow, bail};
use buildbroker::{
    capacity, client, environment, lifecycle, protocol::Response, run, runtime::Paths, stats,
    wrapper_paths, wrappers,
};
use getoptsargs::prelude::*;
use std::env;
use std::ffi::OsString;
use std::io::{self, Write};

/// Registers a command that accepts no options.
fn no_options(builder: CommandBuilder) -> CommandBuilder {
    builder
}

/// Resolves an explicit CLI or environment capacity without selecting a default.
fn requested_capacity(option: Option<String>) -> Result<Option<usize>> {
    let value = match option {
        Some(value) => Some(value),
        None => env::var_os("BUILDBROKER_JOBS")
            .map(|value| value.into_string().map_err(|_| anyhow!("jobs must be UTF-8")))
            .transpose()?,
    };
    value.as_deref().map(capacity::parse).transpose()
}

/// Registers the executable and arguments forwarded by the run command.
fn run_options(builder: CommandBuilder) -> CommandBuilder {
    builder.posarg("COMMAND", "command to execute (optionally preceded by --)").trailarg(
        "ARG",
        0,
        usize::MAX,
        "arguments passed unchanged to the command",
    )
}

/// Registers the shared job capacity option.
fn start_options(builder: CommandBuilder) -> CommandBuilder {
    builder.optopt("j", "jobs", "shared job capacity (default: available CPUs)", "N")
}

/// Registers the statistics counter reset flag.
fn stats_options(builder: CommandBuilder) -> CommandBuilder {
    builder.optflag("", "zero", "reset statistics before printing them")
}

/// Registers the basename of a managed wrapper.
fn wrapper_options(builder: CommandBuilder) -> CommandBuilder {
    builder.posarg("NAME", "command basename to wrap")
}

/// Validates the wrapper basename and reports CLI usage errors.
fn wrapper_name(command: &Matches) -> Option<&str> {
    let name = command.arg_pos("NAME");
    if wrapper_paths::valid_name(name) {
        Some(name)
    } else {
        eprintln!("Usage error: Invalid wrapper basename: {name}");
        None
    }
}

/// Installs the wrapper requested by the command line.
fn add_wrapper(_app: Matches, command: Matches) -> Result<i32> {
    let Some(name) = wrapper_name(&command) else { return Ok(2) };
    wrappers::add(name)?;
    Ok(0)
}

/// Prints the managed wrapper basenames.
fn list_wrappers(_app: Matches, _command: Matches) -> Result<i32> {
    for name in wrappers::list()? {
        println!("{name}");
    }
    Ok(0)
}

/// Prints shell assignments without starting the daemon.
fn print_env(_app: Matches, _command: Matches) -> Result<i32> {
    io::stdout().lock().write_all(&environment::print(&Paths::locate()?)?)?;
    Ok(0)
}

/// Removes the wrapper requested by the command line.
fn remove_wrapper(_app: Matches, command: Matches) -> Result<i32> {
    let Some(name) = wrapper_name(&command) else { return Ok(2) };
    wrappers::remove(name)?;
    Ok(0)
}

/// Executes the command and arguments selected by the CLI parser.
fn run(_app: Matches, command: Matches) -> Result<i32> {
    run::execute(
        command.arg_pos("COMMAND").into(),
        command.arg_trail().iter().map(OsString::from),
    )?;
    Ok(0)
}

/// Runs the foreground daemon with the requested capacity.
fn serve(_app: Matches, command: Matches) -> Result<i32> {
    let requested = requested_capacity(command.opt_str("jobs"))?;
    lifecycle::serve(&Paths::discover()?, requested)?;
    Ok(0)
}

/// Starts the daemon and prints its shell environment assignments.
fn start(_app: Matches, command: Matches) -> Result<i32> {
    let requested = requested_capacity(command.opt_str("jobs"))?;
    let paths = Paths::discover()?;
    let output = environment::print(&paths.directory)?;
    lifecycle::start(&paths, requested)?;
    io::stdout().lock().write_all(&output)?;
    Ok(0)
}

/// Prints a statistics snapshot, optionally resetting counters first.
fn stats(_app: Matches, command: Matches) -> Result<i32> {
    let snapshot = client::stats(&Paths::discover()?, command.opt_present("zero"))?;
    stats::print(&mut io::stdout().lock(), &snapshot)?;
    Ok(0)
}

/// Prints daemon status and returns a failure status when absent.
fn status(_app: Matches, _command: Matches) -> Result<i32> {
    match client::status(&Paths::discover()?)? {
        Some(Response::Status { active, draining, jobs, pid, waiting }) => {
            println!(
                "running: pid={pid} jobs={jobs} active_builds={active} waiting_builds={waiting} draining={draining}"
            );
            Ok(0)
        }

        None => {
            println!("not running");
            Ok(1)
        }

        response => bail!("unexpected status: {response:?}"),
    }
}

/// Waits for the per-user daemon to stop.
fn stop(_app: Matches, _command: Matches) -> Result<i32> {
    lifecycle::stop(&Paths::discover()?)?;
    Ok(0)
}

/// Forwards run arguments as OS strings and maps setup failures to exit status 125.
fn intercept_run() -> Option<i32> {
    let mut arguments = env::args_os().skip(1);
    if arguments.next().is_none_or(|argument| argument != "run") {
        return None;
    }
    let name =
        arguments.next().and_then(|arg| if arg == "--" { arguments.next() } else { Some(arg) });
    let Some(name) = name else {
        eprintln!("Usage error: Missing command for `buildbroker run`");
        return Some(2);
    };
    Some(match run::execute(name, arguments) {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("buildbroker: {error:#}");
            125
        }
    })
}

/// Runs the command-line application and returns its exit status.
fn dispatch() -> i32 {
    if let Some(status) = intercept_run() {
        return status;
    }
    Builder::new("BuildBroker", env!("CARGO_PKG_VERSION"), env::args())
        .copyright("Copyright 2026 Julio Merino")
        .homepage(env!("CARGO_PKG_REPOSITORY"))
        .bugs("https://github.com/jmmv/buildbroker/issues")
        .manpage("buildbroker", "1")
        .cmd("add-wrapper", "add a managed command wrapper", wrapper_options, add_wrapper)
        .cmd("list-wrappers", "list managed command wrappers", no_options, list_wrappers)
        .cmd("print-env", "print shell environment assignments", no_options, print_env)
        .cmd("remove-wrapper", "remove a managed command wrapper", wrapper_options, remove_wrapper)
        .cmd("run", "run a command through the shared job budget", run_options, run)
        .cmd("serve", "run the per-user buildbroker in the foreground", start_options, serve)
        .cmd("start", "start the per-user buildbroker", start_options, start)
        .cmd("stats", "show daemon statistics", stats_options, stats)
        .cmd("status", "inspect the per-user buildbroker", no_options, status)
        .cmd("stop", "stop the per-user buildbroker", no_options, stop)
        .run(command_dispatcher)
}

/// Runs the application and exits with its command status.
fn main() {
    std::process::exit(dispatch());
}
