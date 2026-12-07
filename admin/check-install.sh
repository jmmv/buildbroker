#!/bin/sh
# BuildBroker
# Copyright 2026 Julio Merino.
# All rights reserved.
#
# Redistribution and use in source and binary forms, with or without
# modification, are permitted provided that the following conditions are
# met:
#
# * Redistributions of source code must retain the above copyright
#   notice, this list of conditions and the following disclaimer.
# * Redistributions in binary form must reproduce the above copyright
#   notice, this list of conditions and the following disclaimer in the
#   documentation and/or other materials provided with the distribution.
#
# THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS
# "AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT
# LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR
# A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT
# OWNER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
# SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT
# LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
# DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
# THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
# (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
# OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
set -eu
# Give the staged installation predictable directory permissions.
umask 022
make_cmd=$1
prefix=$2
bindir=$3
docdir=$4
man1dir=$5
mtree=$6
manifest=$7
if test -z "$mtree"; then
    echo 'mtree is required for installcheck; install it and run configure again' >&2
    exit 1
fi
stage=$(mktemp -d)
cleanup() {
    if test -x "$stage$bindir/buildbroker"; then
        BUILDBROKER_RUNTIME_DIR="$stage/runtime" "$stage$bindir/buildbroker" stop >/dev/null 2>&1 || :
    fi
    rm -rf "$stage"
}
trap cleanup EXIT HUP INT TERM
# An up-to-date release build must be installable without Cargo.
"$make_cmd" install CARGO=false DESTDIR="$stage" prefix="$prefix" bindir="$bindir" docdir="$docdir" man1dir="$man1dir"
# Some mtree versions report extra or missing entries without failing.
if mtree_output=$("$mtree" -f "$manifest" -p "$stage$prefix") && test -z "$mtree_output"; then
    :
else
    printf '%s\n' "$mtree_output" >&2
    exit 1
fi
"$stage$bindir/buildbroker" help > "$stage/stdout" 2> "$stage/stderr"
grep -F "BuildBroker home page: https://github.com/jmmv/buildbroker" "$stage/stdout" >/dev/null
test ! -s "$stage/stderr"
BUILDBROKER_RUNTIME_DIR="$stage/runtime" "$stage$bindir/buildbroker" start -j 2 \
    > "$stage/stdout" 2> "$stage/stderr"
test ! -s "$stage/stderr"
BUILDBROKER_RUNTIME_DIR="$stage/runtime" "$stage$bindir/buildbroker" status > "$stage/stdout"
grep -F 'jobs=2 active_builds=0 waiting_builds=0 draining=false' "$stage/stdout" >/dev/null
BUILDBROKER_RUNTIME_DIR="$stage/runtime" "$stage$bindir/buildbroker" run sh -c 'exit 0'
BUILDBROKER_RUNTIME_DIR="$stage/runtime" "$stage$bindir/buildbroker" stats > "$stage/stdout"
grep -E '^Max jobs +2$' "$stage/stdout" >/dev/null
XDG_DATA_HOME="$stage/data" "$stage$bindir/buildbroker" add-wrapper sh
XDG_DATA_HOME="$stage/data" "$stage$bindir/buildbroker" list-wrappers > "$stage/stdout"
grep -x sh "$stage/stdout" >/dev/null
PATH="$stage/data/buildbroker/bin:$stage$bindir:$PATH" XDG_DATA_HOME="$stage/data" \
    BUILDBROKER_RUNTIME_DIR="$stage/runtime" "$stage/data/buildbroker/bin/sh" -c 'exit 0'
XDG_DATA_HOME="$stage/data" "$stage$bindir/buildbroker" remove-wrapper sh
rm -rf "$stage/data"
BUILDBROKER_RUNTIME_DIR="$stage/runtime" "$stage$bindir/buildbroker" stop
test ! -e "$stage/runtime/control.sock"
rm -rf "$stage/runtime"
rm "$stage/stdout" "$stage/stderr"
"$make_cmd" uninstall DESTDIR="$stage" prefix="$prefix" bindir="$bindir" docdir="$docdir" man1dir="$man1dir"
if test -n "$(find "$stage" ! -type d -print)"; then
    echo 'Uninstall left installed files behind' >&2
    exit 1
fi
