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
AUTOMAKE_OPTIONS = no-dependencies

dist_doc_DATA = LICENSE NEWS.md README.md
dist_man1_MANS = man/buildbroker.1
rust_sources = src/wrappers.rs src/accounting.rs \
	src/admission.rs \
	src/capacity.rs \
	src/client.rs \
	src/daemon.rs \
	src/descriptors.rs \
	src/environment.rs \
	src/execution_admission.rs \
	src/inherited.rs \
	src/lib.rs \
	src/lifecycle.rs \
	src/locks.rs \
	src/main.rs \
	src/pool.rs \
	src/protocol.rs \
	src/run.rs \
	src/runtime.rs \
	src/snapshot.rs \
	src/stats.rs \
	src/wrapper_paths.rs
rust_tests = tests/suites/wrappers_suite.rs tests/common/mod.rs \
	tests/common/native.rs \
	tests/common/service.rs \
	tests/fixtures/build.rs \
	tests/fixtures/native.rs \
	tests/integration_test.rs \
	tests/suites/admission_suite.rs \
	tests/suites/cargo_suite.rs \
	tests/suites/cli_suite.rs \
	tests/suites/environment_suite.rs \
	tests/suites/execution_suite.rs \
	tests/suites/lifecycle_suite.rs \
	tests/suites/mod.rs \
	tests/suites/native_suite.rs \
	tests/suites/serve_suite.rs \
	tests/suites/stats_suite.rs
rust_manifests = Cargo.toml Cargo.lock rust-toolchain.toml
EXTRA_DIST = RELEASE.md admin/update-version.sh admin/release-notes.sh \
	.github/workflows/release.yml install.mtree \
	$(rust_sources) $(rust_tests) $(rust_manifests) \
	rustfmt.toml prek.toml .gitignore .cargo/audit.toml \
	admin/check-dependencies.sh admin/check-install.sh admin/check-sources.sh \
	admin/check-markers.sh .github/workflows/test.yml .github/workflows/audit.yml

cargo_target_dir = $(abs_top_builddir)/target
cargo_env = CARGO_TARGET_DIR="$(cargo_target_dir)"
cargo_manifest = --manifest-path="$(abs_top_srcdir)/Cargo.toml"
release_binary = $(cargo_target_dir)/release/buildbroker

.PHONY: debug release lint
all-local: release
release: $(release_binary)

$(release_binary): Makefile $(addprefix $(srcdir)/,$(rust_manifests) $(rust_sources))
	cd "$(abs_top_srcdir)" && $(cargo_env) $(CARGO) build $(cargo_manifest) --locked --release
	@# Cargo can reuse the binary even when a Make prerequisite is newer.
	test -x "$@" && touch "$@"

debug:
	cd "$(abs_top_srcdir)" && $(cargo_env) $(CARGO) build $(cargo_manifest) --locked
check-local: debug
	cd "$(abs_top_srcdir)" && $(cargo_env) $(CARGO) test $(cargo_manifest) --locked
	cd "$(abs_top_srcdir)" && sh admin/check-sources.sh
lint:
	cd "$(abs_top_srcdir)" && $(cargo_env) prek run --all-files
clean-local:
	cd "$(abs_top_srcdir)" && $(cargo_env) $(CARGO) clean $(cargo_manifest)
install-exec-local: $(release_binary)
	$(MKDIR_P) "$(DESTDIR)$(bindir)"
	$(INSTALL_PROGRAM) "$(release_binary)" "$(DESTDIR)$(bindir)/buildbroker"
uninstall-local:
	rm -f "$(DESTDIR)$(bindir)/buildbroker"
installcheck-local: release
	sh "$(abs_top_srcdir)/admin/check-install.sh" "$(MAKE)" "$(prefix)" "$(bindir)" "$(docdir)" "$(man1dir)" \
		"$(MTREE)" "$(abs_top_srcdir)/install.mtree"

# Check NEWS.md instead of Automake's conventional NEWS file.
.PHONY: check-news
check-news: Makefile $(srcdir)/NEWS.md
	@case "$$(sed 15q "$(srcdir)/NEWS.md")" in \
	*"$(VERSION)"*) : ;; \
	*) \
	    echo "NEWS.md not updated; not releasing" 1>&2; \
	    exit 1 \
	    ;; \
	esac

dist-hook: check-news
