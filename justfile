# Docket developer commands. `just` lists them.
# Tiers: `check` = every offline gate (fast enough for agents to run often);
#        `ci`    = check + build + coverage; `audit` needs the network.

set shell := ["bash", "-euo", "pipefail", "-c"]

export PATH := justfile_directory() / ".tools/bin" + ":" + env("PATH")

nextest_unit := "(kind(lib) | kind(bin)) and not test(/(^|::)prop_/)"

[private]
default:
    @just --list --unsorted

# Install dependencies, pinned tools (into ./.tools) and git hooks.
setup:
    bun install --frozen-lockfile
    scripts/bootstrap-tools.sh
    rustup show active-toolchain >/dev/null || rustup toolchain install
    scripts/vendor-sources.sh
    cd blood && blood pkg fetch
    bun run hooks:install

# Report tool versions; fails if anything required is missing.
doctor:
    #!/usr/bin/env bash
    set -uo pipefail
    status=0
    report() { local label="$1"; shift; if out="$("$@" 2>/dev/null | head -n1)" && [[ -n "$out" ]]; then printf '  %-15s %s\n' "$label" "$out"; else printf '  %-15s MISSING (run: just setup)\n' "$label"; status=1; fi; }
    report bun bun --version
    report node node --version
    report rustc rustc --version
    report just just --version
    for subcommand in nextest deny audit machete llvm-cov insta; do
      report "cargo-$subcommand" cargo "$subcommand" --version
    done
    report gitleaks gitleaks version
    report blood blood --version
    [[ -d blood/semantic/vendor ]] || { echo "  C sources       MISSING (run: just setup)"; status=1; }
    [[ -d node_modules ]] || { echo "  node_modules    MISSING (run: just setup)"; status=1; }
    exit "$status"

# Format everything in place.
fmt:
    bun run fmt
    cargo fmt --all

# Verify formatting without writing.
fmt-check:
    bun run fmt:check
    cargo fmt --all --check

# Lint TypeScript (type-aware oxlint), Rust (clippy, warnings denied) and Blood.
lint: lint-ts lint-rust lint-blood

lint-ts:
    bun run lint

lint-rust:
    cargo clippy --workspace --all-targets --locked -- -D warnings

lint-blood:
    cd blood && blood lint

# Type-check TypeScript (Effect-aware tsgo), Rust and Blood.
typecheck:
    bun run typecheck
    cargo check --workspace --all-targets --locked
    cd blood && blood check

# All test tiers in every language.
test: test-ts test-rust test-blood

# Unit tests only: the inner TDD loop.
test-fast:
    bun run test:unit
    cargo nextest run --workspace --locked -E '{{ nextest_unit }}'

test-ts:
    bun run test

test-rust:
    cargo nextest run --workspace --locked
    cargo test --workspace --doc --locked

# The Blood version (ADR 0012). Pass a package or `-k TEXT` for part of it.
[positional-arguments]
test-blood *options:
    cd blood && blood test "$@"

# Property-based tests; raise iterations with DOCKET_PROPERTY_RUNS / PROPTEST_CASES.
test-property:
    bun run test:property
    cargo nextest run --workspace --locked -E 'test(/(^|::)prop_/)'

test-integration:
    bun run test:integration
    cargo nextest run --workspace --locked -E 'kind(test)'

# Coverage reports in ./coverage (no thresholds yet).
coverage:
    bun run coverage
    cargo llvm-cov nextest --workspace --locked --html --output-dir coverage/rust

# Unused code/dependencies, duplication, complexity (TS: fallow; Rust: machete).
dead-code:
    bun run dead-code
    cargo machete

# Scan git history for committed secrets (offline).
secrets:
    gitleaks git --no-banner --redact

# Dependency advisories, licenses and sources. Needs network.
audit:
    bun audit
    cargo deny --locked check
    cargo audit

# Every offline quality gate. Run before handing work back.
check: fmt-check lint typecheck test dead-code secrets

build:
    cargo build --workspace --locked

# Regenerate the cross-language contract from the Rust types (ADR 0005).
update-contract:
    DOCKET_UPDATE_CONTRACT=1 cargo nextest run -p docket-surfaces the_committed_schema_is_current
    bun run --filter @docket/contracts generate
    bunx oxfmt packages/contracts

# Open the native app. Pass its options, e.g. `just dev-desktop --demo`.
[positional-arguments]
dev-desktop *options:
    cargo run -p docket-desktop-host -- "$@"

# Build the Blood version into target/blood/docket.
build-blood:
    mkdir -p target/blood
    cd blood && blood build desktop.main -o ../target/blood/docket --release

# Open the Blood version. Pass its options, e.g. `just dev-blood --demo`.
[positional-arguments]
dev-blood *options: build-blood
    target/blood/docket "$@"

# Sign in with ChatGPT, for reviews with `--provider chatgpt`. `--another` changes the account.
[positional-arguments]
sign-in *options:
    bun --no-env-file --config=/dev/null packages/orchestrator/src/main.ts account sign-in "$@"

# Sign out of ChatGPT, here and at OpenAI.
sign-out:
    bun --no-env-file --config=/dev/null packages/orchestrator/src/main.ts account sign-out

# Draw every scene of the Blood version to target/blood/ui. No window.
snapshot-blood: build-blood
    #!/usr/bin/env bash
    set -euo pipefail
    out=target/blood/ui
    mkdir -p "$out"
    for scene in inbox breakdown diff analyzing finding panel comment palette; do
        for theme in light dark; do
            # `--headless-render` has to come first: Blood UI reads it, not Docket.
            target/blood/docket --headless-render "$out/$scene-$theme.png" --frames 40 \
                --theme "$theme" --data-folder "$(mktemp -d)" --scene "$scene" >/dev/null &
        done
        wait
    done
    echo "$out"

# Draw every scene, and a scripted review of the demo, to images and trees in target/ui. No window.
snapshot-ui:
    #!/usr/bin/env bash
    set -euo pipefail
    cargo build -p docket-desktop-host --locked
    out=target/ui
    mkdir -p "$out"
    draw() {
        local name="$1"; shift
        local data; data="$(mktemp -d)"
        target/debug/docket-desktop-host --data-folder "$data" --size 1360x860 \
            --snap "$out/$name.png" --tree "$out/$name.json" "$@" 2>"$out/$name.log"
        echo "$out/$name.png"
    }
    for scene in inbox breakdown diff analyzing finding panel comment; do
        for theme in light dark; do
            draw "$scene-$theme" --scene "$scene" --theme "$theme" &
        done
        wait
    done
    draw demo-review --theme light --script fixtures/scripts/demo-review.json --at 7

# Compile the orchestrator into one program that needs no Bun, beside the Blood version, which finds it there.
build-orchestrator:
    mkdir -p target/blood
    bun build packages/orchestrator/src/main.ts --compile --no-compile-autoload-dotenv --no-compile-autoload-bunfig --outfile target/blood/docket-orchestrator

# Time a large review without a window. Prints JSON; compare runs on one machine only.
bench-review:
    cargo run --release -p docket-desktop-host --example bench_review

# Score Docket's checks on the labelled changes in fixtures/evaluation.
evaluate:
    cargo nextest run -p docket-analysis --test evaluation docket_checks --no-capture

# IPC tests: both ends alone, then the Rust supervisor with the real orchestrator.
test-ipc:
    bunx vitest run packages/orchestrator packages/contracts
    cargo nextest run -p docket-analysis

# UI tests: the view tree through Rune's headless runtime, and the program with --snap and --script.
test-ui:
    cargo nextest run -p docket-workspace -p docket-desktop-host

# Local superset of CI: every offline gate plus build and coverage.
ci: check build coverage

# Remove build, coverage and tool caches (keeps node_modules and ./.tools).
clean:
    cargo clean
    rm -rf coverage .fallow
