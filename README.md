# BuildBroker

BuildBroker is a build coordination service for Unix-like systems to prevent
system resource overload.  BuildBroker maintains a limited pool of tokens that
represent job slots and hands them out to expensive processes like compilers or
linkers, delaying their startup when all tokens are in use.  Cooperating build
systems like Cargo, Ninja, or GNU Make join the token pool so that the processes
they spawn are also subject to the same budget.

Technically, BuildBroker implements GNU Make's [POSIX jobserver
protocol](https://www.gnu.org/software/make/manual/html_node/POSIX-Jobserver.html)
as a standalone server process.  Traditionally, the top-level build system
process acts as the jobserver, but that restricts resource limits to just one
build.  BuildBroker breaks that single-build barrier and allows coordinating
more than one build, even from different build systems.

In other words: if you are running multiple concurrent builds---maybe because
your many AI agents decide to start them at random points in time---and your
system stutters due to resource overload, BuildBroker is for you.

Disclaimer: While this `README.md` is human-written, the code in this project has
been fully vibecoded.  I have peeked under the covers a little to guide the AI
towards a specific structure, but very, very briefly.

**BuildBroker uses version 0.0.0 as a placeholder until its first release.**

See the [release notes](NEWS.md) for information about the changes in this and
all previous releases.

## Usage

Start BuildBroker from your shell startup script:

```shell
# Add this to e.g. ~/.bashrc or ~/.zshrc.
eval "$(buildbroker start)"
```

The startup operation is idempotent.  The `eval` is important because this
command prints a modified `PATH` variable that is needed for command interception
to work (after you register wrappers as described below).

Once the server is running, you can explicitly dispatch builds to it, like this:

```shell
# Run an explicit build via BuildBroker.
buildbroker run cargo build
```

The command above will grab a job slot for `cargo` itself and configure the
environment so that `cargo` knows that it is part of a jobserver-enabled build.
All subprocesses started from there on will also grab tokens from the same
jobserver.

However, expecting scripts and automation tools to know to prefix all
invocations with `buildbroker run` is unreasonable.  Therefore, BuildBroker
supports installing wrappers that intercept raw build calls and make sure they
join the same token pool.  For example:

```shell
# Register wrappers for automatic BuildBroker registration.
buildbroker add-wrapper cargo
buildbroker add-wrapper make
```

These wrappers are created in the XDG data home (if possible) and delegate to
their corresponding binary that appears next in the `PATH`.  For example: the
`cargo` wrapper will be installed as `~/.local/share/buildbroker/bin/cargo` and
this wrapper will invoke `~/.cargo/bin/cargo`.

## Installation

### From a release archive (preferred)

Once a release is available, download its source archive from the
[releases page](https://github.com/jmmv/buildbroker/releases).  Unpack the
archive, install a Rust toolchain and GNU Make, and then run:

```shell
mkdir build && cd build
../configure
make
sudo make install
```

This installs to `/usr/local` by default.  To use another prefix, specify it
when configuring the build:

```shell
../configure --prefix=/opt/local
make
sudo make install
```

### From a Git checkout

Install GNU Autoconf and GNU Automake, and then run:

```shell
autoreconf -is
```

Afterward, follow the installation instructions for a release archive above.

### From crates.io

Once BuildBroker is published to crates.io, run:

```shell
cargo install buildbroker
```

This will result in a functional installation but does not install any of the
supporting documentation.

## Documentation

Once `buildbroker` is installed, take a look at the `buildbroker(1)` manual page
for detailed usage information.
