# BuildBroker

BuildBroker is a per-user build coordination service for Unix-like systems.
Standalone jobserver for per-user build coordination.  Independent builds share
a native GNU make/Cargo job budget.

Homepage: <https://github.com/jmmv/buildbroker>
Issues: <https://github.com/jmmv/buildbroker/issues>

## Usage

```
eval "$(buildbroker start -j 8)"
buildbroker status
buildbroker run cargo build
buildbroker stats
buildbroker stop
```

`start` detaches the daemon, writes diagnostics to a private `daemon.log`, and
prints shell-quoted runtime-directory and PATH exports.  Capacity comes from `--jobs`
(or `-j`), then `BUILDBROKER_JOBS`, then available CPUs.  An existing daemon must
match an explicit capacity request; stop it before selecting another capacity.
`status` returns 0 when responsive and 1 when absent; `stop` fails when absent
and waits for complete teardown.
`buildbroker help` and `buildbroker version` do not access runtime configuration.

Runtime discovery uses `BUILDBROKER_RUNTIME_DIR`, then the XDG runtime base plus
`buildbroker`, then `/tmp/buildbroker-<uid>` when no usable XDG runtime base
exists.  The selected directory must be absolute UTF-8 without whitespace, owned
by the user, and inaccessible to group/others.  Symlink directories and unsafe
lock or log files are rejected.  Stable lock files remain after shutdown.
Ordinary control connections and reads/writes have bounded deadlines.

`buildbroker serve` runs the daemon in the foreground, accepts the same capacity
options as `start`, and prints no environment assignments.

`buildbroker print-env` prints shell exports for runtime discovery and PATH
without starting the daemon or creating directories.

`buildbroker run [--] COMMAND [ARG ...]` executes commands through the shared
GNU make/Cargo job budget and starts the daemon when needed.  Arguments, working
directory, environment, streams, exit status, and signals pass through.
Nested native jobservers reuse their inherited allocation.  Setup failures
return 125; a missing command returns 2.  Stop drains admitted builds while
rejecting queued and new independent builds.

`buildbroker stats` prints socket/FIFO paths, PID, UTC start/reset times, maximum
jobs, available/unavailable tokens, active/processed builds, and draining state.
`stats --zero` resets the processed count and reset time before printing.
Counts are snapshots; unavailable tokens include native holders and lost tokens.

Manage per-user shell wrappers with:

```
buildbroker add-wrapper cargo
buildbroker add-wrapper cc
buildbroker list-wrappers
buildbroker remove-wrapper cc
```

Wrappers live in `$XDG_DATA_HOME/buildbroker/bin`, defaulting to
`~/.local/share/buildbroker/bin`.  Each is an executable shell script that calls
`buildbroker run TOOL_NAME "${@}"`.  Keep `buildbroker` in PATH.  Adding wrappers
does not require tools to be installed and does not start the daemon.

`start` and `print-env` prepend the managed bin directory only when absent.
For bare command names, `run` searches PATH after the managed directory when it
is present, otherwise the whole PATH.  Equivalent managed directory entries are
skipped to prevent recursion.  Explicit command paths run directly; paths into
the managed directory are rejected.  The child's PATH remains intact for nested
wrapped tools.  Scripts can also be invoked explicitly outside PATH.

Names must start with an ASCII letter or digit and contain only ASCII letters,
digits, `_`, `.`, `+`, or `-`.  `buildbroker` and `buildbroker-wrapper` are reserved.
Adding existing names and removing absent names succeed.  Listing prints sorted
names.  The managed bin directory belongs to BuildBroker: unexpected names,
symlinks, and non-regular entries cause an error.  Application directories must
be owned by the user, real directories, and not writable by group or others.
Updates atomically replace scripts.  No separate wrapper executable is needed.

## Build and install

Install Rust 1.100 through rustup, Autoconf 2.69 or newer, and Automake 1.16
or newer.  On FreeBSD use GNU make (`gmake`) for the commands below.

```
autoreconf -is
mkdir build
cd build
../configure --prefix=/usr/local
make -j4
make check
make installcheck
make distcheck
make install
```

`make debug` builds the debug executable and `make release` builds the release
executable.  Cargo uses a build-local target directory, including when building
outside the source tree.  `make clean` removes Cargo outputs.

Installation respects `--bindir`, `--docdir`, `--mandir`, and other normal
configure directory options.  Use `make install DESTDIR=/path/to/stage` to stage
an installation and `make uninstall` with the same directory settings to remove
it.  `make installcheck` verifies installation and complete removal in a
temporary stage.  The `buildbroker(1)` manual documents current commands.

## Development

Run `cargo build --locked`, `cargo build --locked
--release`, and `cargo test --locked` for direct Cargo builds.
Integration tests use isolated runtime directories and daemon cleanup guards.
Install prek 0.5.3, cargo-machete 0.9.2, ShellCheck, and cargo-audit 0.22.2.  Run
`prek run --all-files` (or `make lint`) and `cargo audit -D warnings` before
submitting changes.  `.cargo/audit.toml` records the maintenance advisory
exception for the required daemonize dependency.  `admin/check-sources.sh`
verifies explicit distribution lists.  Render the manual with `groff -Tutf8
-mdoc man/buildbroker.1` (or `mandoc` on FreeBSD).  Linux CI exercises
builds, staged installation, and source archive builds with `make distcheck`.

Copyright 2026 Julio Merino.  Licensed under BSD-2-Clause; see LICENSE.

When the last active build lease closes, BuildBroker restores the FIFO to its
configured capacity, recovering lost or excess tokens.  Descendants retaining an
inherited lease delay recovery even after their parent exits.  All users of the
broker FIFO must retain that lease while using it.  Recovery cannot reclaim lost
tokens while another build remains active.  Cumulative statistics are preserved.
