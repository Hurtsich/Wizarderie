# The three gates are `check`, `build` and `e2e`: each writes .tmp/<name>.log and ends on one line that
# says the result (scripts/logged.sh). CARGO_TARGET_DIR is whatever the environment says.
# `check` also plays the desktop shell's (`check-app`), and skips it, saying so, where Tauri's system
# libraries are missing.
SHELL := /bin/bash

# Libraries `wzdr-app` needs to compile on Linux (pkg-config names).
TAURI_LIBS := webkit2gtk-4.1 javascriptcoregtk-4.1 gtk+-3.0 libsoup-3.0
E2E_SUITES := core ui
# Shell: sets $$missing to what this machine lacks to compile `wzdr-app`, empty when nothing (Linux only).
find_missing = missing=""; if [[ $$(uname -s) == Linux ]]; then \
	  if command -v pkg-config > /dev/null; then \
	    for lib in $(TAURI_LIBS); do pkg-config --exists $$lib || missing="$$missing $$lib"; done; \
	  else missing=" pkg-config"; fi; \
	fi

NPM_STAMP := app/node_modules/.package-lock.json
# $(call types_into,<openapi.json>,<schema.d.ts>)
types_into = cargo run -q -p wzdr-server --example openapi > $(1) && \
	app/node_modules/.bin/openapi-typescript $(1) -o $(2)

.PHONY: docs docs-check check build e2e e2e-families e2e-suites e2e-core e2e-ui check-app check-app-if-possible app deps types types-check web fmt

check: ## every file in git, fmt, clippy, tests, desktop shell (if its libraries are there), front dependencies, generated types, front, docs/html, public
	@scripts/logged.sh check \
	  files='scripts/untracked-check.sh' \
	  fmt='cargo fmt --all --check' \
	  clippy='cargo clippy --workspace --exclude wzdr-app --all-targets -- -D warnings' \
	  test='cargo test --workspace --exclude wzdr-app && scripts/tests/gates.sh' \
	  app='$(MAKE) --no-print-directory check-app-if-possible' \
	  deps='$(MAKE) --no-print-directory deps' \
	  types='$(MAKE) --no-print-directory types-check' \
	  web='$(MAKE) --no-print-directory web' \
	  docs='$(MAKE) --no-print-directory docs-check' \
	  public='scripts/public-check.sh'

build: ## the page into app/dist, then the release binary
	@scripts/logged.sh build \
	  deps='$(MAKE) --no-print-directory deps' \
	  page='cd app && npm run build' \
	  binary='cargo build --release -p wzdr'

# The desktop application embeds the page only with `custom-protocol`: without it the binary asks the
# Vite server of `tauri dev` for it, which an installed board refuses.
app: deps ## builds the page, then installs `wzdr` and the desktop application `wzdr-app` beside it
	@$(find_missing); \
	[[ -z $$missing ]] || { echo "app: FAILED: missing system library:$$missing (see CONTRIBUTING.md)"; exit 1; }
	cd app && npm run build
	cargo install --path crates/wzdr --locked
	cargo install --path app/src-tauri --locked --features tauri/custom-protocol

e2e: ## builds, then the suites TEST_ONLY names (core, ui); all of them when it is empty
	@scripts/logged.sh e2e \
	  build='$(MAKE) --no-print-directory build' \
	  suites='$(MAKE) --no-print-directory e2e-suites'

# Every suite asked for runs, even after a red one: the final line names each red suite, so that a
# replay of the red ones alone leaves none unplayed.
e2e-suites:
	@only="$${TEST_ONLY:-$(E2E_SUITES)}"; [[ $$only != all ]] || only="$(E2E_SUITES)"; \
	red=""; for suite in $$only; do \
	  echo "::step e2e suite $$suite"; \
	  $(MAKE) --no-print-directory e2e-$$suite || red="$$red $$suite"; \
	done; \
	[[ -z $$red ]] || { [[ -z $${LOGGED_FAILED:-} ]] || echo $$red > "$$LOGGED_FAILED"; exit 1; }

e2e-core:
	@if compgen -G 'crates/wzdr/tests/e2e_*.rs' > /dev/null; then \
	  cargo test --release -p wzdr --test 'e2e_*' -- --ignored; \
	else \
	  echo "::note e2e core: no suite yet (no crates/wzdr/tests/e2e_*.rs)"; \
	fi

e2e-ui:
	@set -o pipefail; mkdir -p .tmp; \
	(cd app && npm run --silent e2e) 2>&1 | tee .tmp/e2e-ui.log || exit 1; \
	grep -E '^ +[0-9]+ (passed|skipped|flaky)' .tmp/e2e-ui.log | sed -E 's/^ +/::note e2e ui: /' || true

e2e-families: ## reads changed paths on stdin, prints none, core, ui or all
	@core=0; ui=0; while IFS= read -r path; do \
	  case $$path in \
	    ''|docs/*|skills/*|*.md) ;; \
	    app/*) ui=1 ;; \
	    crates/*|scripts/*|Makefile) core=1 ;; \
	    *) core=1; ui=1 ;; \
	  esac; \
	done; \
	case $$core$$ui in 00) echo none ;; 10) echo core ;; 01) echo ui ;; *) echo all ;; esac

check-app: ## the desktop shell; fails when Tauri's system libraries are missing
	@$(find_missing); \
	[[ -z $$missing ]] || { echo "check-app: FAILED: missing system library:$$missing (see CONTRIBUTING.md)"; exit 1; }
	cargo clippy -p wzdr-app --all-targets -- -D warnings
	cargo test -p wzdr-app

# The step of `check`: a machine without the libraries still plays the rest of the gate.
check-app-if-possible:
	@$(find_missing); \
	if [[ -n $$missing ]]; then \
	  echo "::note check app: desktop shell NOT checked, missing system library:$$missing (see CONTRIBUTING.md)"; \
	else \
	  $(MAKE) --no-print-directory check-app; \
	fi

# Installs the front's dependencies when node_modules is older than the lock file.
deps: $(NPM_STAMP)
$(NPM_STAMP): app/package.json app/package-lock.json
	cd app && npm ci --no-audit --no-fund
	@touch $@

types: deps ## regenerates openapi.json and app/src/api/schema.d.ts
	@mkdir -p .tmp/types
	$(call types_into,.tmp/types/openapi.json,.tmp/types/schema.d.ts)
	cp .tmp/types/openapi.json openapi.json
	cp .tmp/types/schema.d.ts app/src/api/schema.d.ts

# Generates beside, and compares: a check rewrites no tracked file.
types-check: deps
	@mkdir -p .tmp/types
	$(call types_into,.tmp/types/openapi.json,.tmp/types/schema.d.ts)
	@diff -u openapi.json .tmp/types/openapi.json && diff -u app/src/api/schema.d.ts .tmp/types/schema.d.ts \
	  || { echo "the generated files differ from the code: run 'make types' and commit"; exit 1; }

web: deps ## type check, lint and tests of the front
	cd app && npm run --silent typecheck && npm run --silent lint && npm run --silent test

# docs/html is made from docs/*.md and the figures of app/src, and committed: it opens from the disk.
docs: deps ## writes docs/html
	node app/scripts/docs-html.mjs

# Fails on a stale page, a page of the guide without its schema or its graph, a dead link.
docs-check: deps
	node app/scripts/docs-html.mjs --check

fmt: ## formats the Rust code
	cargo fmt --all
