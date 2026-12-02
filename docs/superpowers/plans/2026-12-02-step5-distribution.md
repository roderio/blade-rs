# Step 5: Distribution and Playground (v0.1.0) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Everything needed to ship v0.1.0 (parser + linter): prebuilt binaries, installs via Cargo, npm, Homebrew, Composer and shell/PowerShell scripts, a GitHub Action, and a WASM playground. Built and verified locally first, then published step by step with the user's OK.

**Architecture:**
- **Binaries and installers:** `dist` (formerly cargo-dist) builds release binaries and writes the GitHub release workflow, the shell/PowerShell installers, the npm package (`blade-rs`) and the Homebrew formula, all from `dist-workspace.toml`.
- **Composer:** a `composer.json` at the repo root ships a small PHP launcher (`vendor/bin/blade`). On first run it downloads the matching release binary, checks its SHA-256, and caches it.
- **GitHub Action:** a composite `action.yml` at the repo root installs a release and runs `blade lint --format github`.
- **Playground:** `crates/blade-wasm` wraps `blade-syntax` and `blade-lint` with `wasm-bindgen`. `playground/` is a static page deployed to GitHub Pages.

**Tech Stack:** Rust 2024 (MSRV 1.85), `dist` 0.30.x, `wasm-bindgen` + `wasm-bindgen-cli` (same pinned version, no `wasm-pack`), the `wasm32-unknown-unknown` target, plain HTML/CSS/JS (no bundler), PHP ≥ 8.1 for the Composer launcher, and GitHub Actions/Pages.

**Spec:** `docs/superpowers/specs/2026-12-02-blade-toolchain-design.md`. Milestone 4 ("Week 8: Distribution + Launch 1") calls for prebuilt binaries via cargo-dist, plus Composer, npm and Homebrew wrappers, a GitHub Action (`blade lint`), and a WASM playground on GitHub Pages that shows the syntax tree and lint results. The launch itself (posts) is not part of this plan.

## Decisions

- **The user's choices (2026-12-02):**
  - The npm package is **`blade-rs`** (`blade-cli` is taken on npm).
  - All commits are rewritten to **`170575546+roderio@users.noreply.github.com`** before the first push.
- **Names:**
  - crates.io: `blade-syntax`, `blade-lint`, `blade-cli`. All three were free on 2026-12-02.
  - Packagist: `roderio/blade-rs`.
  - Homebrew tap: `roderio/homebrew-tap`, so users run `brew install roderio/tap/blade-cli`.
  - Repo: `roderio/blade-rs`. The binary is `blade` everywhere.
- **No `wasm-pack`:** its maintenance is unsettled since the rustwasm org was sunset. Use `cargo build --target wasm32-unknown-unknown` and then `wasm-bindgen --target web`, with the CLI version equal to the `wasm-bindgen` crate version.
- **Composer without a plugin:** Mago's plugin needs an `allow-plugins` entry and a separate install command. The launcher approach needs neither. It costs one PHP startup per run, which is fine for a linter.
- **Release targets:**
  - `x86_64-unknown-linux-gnu` and `aarch64-unknown-linux-gnu`
  - `x86_64-apple-darwin` and `aarch64-apple-darwin`
  - `x86_64-pc-windows-msvc`

  If `dist plan` can't plan the aarch64 Linux build on GitHub runners, drop it and record a ruling.
- **Archives:** `.tar.gz` on Unix, so PHP's `PharData` can unpack them without xz support, and `.zip` on Windows.

## Global Constraints

- **The plan is split into two parts:**
  - Part A is all local and needs no approval beyond this plan.
  - Part B publishes. **Every Part B step needs the user's explicit OK in chat at the moment it runs.** Approving this plan isn't that OK.
- **The user handles all tokens:** npm, crates.io, Homebrew tap and Packagist. Claude never sees, types or stores them. Claude gives the exact command and the user runs it.
- No personal data in committed files. The public GitHub username `roderio` and the noreply address are fine.
- MSRV 1.85 for every crate the CLI depends on. `blade-wasm` is built only for wasm32 on stable, so it's excluded from the 1.85 check if its dependencies need newer Rust (record a ruling if so).
- `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --check` and `cargo test --workspace` stay green, and both corpus gates stay unchanged.
- YAML workflows pass the scratchpad `yamlcheck`. In workflow `run:` scripts, untrusted inputs are passed through `env:`, never interpolated with `${{ }}`.

## Review Focus

1. **Byte offsets vs JS string indices in the playground:** Rust ranges are UTF-8 bytes, while a textarea selection uses UTF-16 code units. A template with `é` or `👋` before a problem must still highlight the right text. Test: Task 4 `ranges_are_utf16_offsets`.
2. **Composer launcher failure modes:**
  - A download or checksum failure gives a clear error and leaves no half-written binary.
  - The exit code of `blade` is passed through unchanged (1 for lint errors).
  - Windows paths with spaces work.
  - A dev install (no tag) explains itself.

  Tests: Task 6 `checksum_mismatch_leaves_nothing`, `exit_code_passes_through`, `dev_version_explains`.
3. **Action script injection:** `inputs.args` must reach `blade` through an environment variable. Test: Task 7 review step (grep for `${{ inputs` inside `run:`).
4. **Only `blade` ships:** `xtask` and `blade-wasm` must not appear in `dist plan` artifacts. Test: Task 3 Step 3.
5. **Crate packaging:** `cargo package` contents must not include `corpus/`, fixtures with personal data, or the plan docs, and path dependencies must carry versions. Test: Task 2 Step 3.

---

## Part A: local

### Task 1: Rewrite commit emails to the noreply address

**Files:** git history only.

- [ ] **Step 1:** Confirm nothing has been pushed yet: `git remote -v` prints nothing.
- [ ] **Step 2:** Rewrite authors and committers on every commit:
  ```bash
  git filter-branch -f --env-filter '
  export GIT_AUTHOR_EMAIL="170575546+roderio@users.noreply.github.com"
  export GIT_COMMITTER_EMAIL="170575546+roderio@users.noreply.github.com"
  ' -- --all
  ```
  Then run `git config --local user.email "170575546+roderio@users.noreply.github.com"`.
- [ ] **Step 3:** Verify: `git log --all --format='%ae%n%ce' | sort -u` prints only the noreply address. `git log --oneline | wc -l` matches the count from before. `cargo test --workspace` still passes.
- [ ] **Step 4:** Remove the backup refs: `git for-each-ref --format='%(refname)' refs/original | xargs -r -n1 git update-ref -d`. Then run `git reflog expire --expire=now --all && git gc --prune=now -q`. No commit needed.

### Task 2: Prepare crates for v0.1.0

**Files:** Modify `Cargo.toml` (workspace version `0.1.0`) and `crates/{blade-syntax,blade-lint,blade-cli}/Cargo.toml`. Create `crates/{blade-syntax,blade-lint,blade-cli}/README.md` and `CHANGELOG.md`.

- [ ] **Step 1:** Edit the manifests:
  - Workspace `version = "0.1.0"`.
  - In the three published crates, `publish = true` (`xtask` stays unpublished). Add `readme = "README.md"`.
  - `keywords`, up to 5: `laravel`, `blade`, `parser`, `linter`, `php` (choose per crate).
  - `categories`: `parser-implementations`, `development-tools`, `command-line-utilities` (per crate).
  - Path dependencies also get `version = "0.1.0"`.
- [ ] **Step 2:** Write the crate READMEs:
  - `blade-syntax`: what it is, a 10-line example, the losslessness guarantee.
  - `blade-lint`: an example of `lint()`, a link to the rules.
  - `blade-cli`: install and usage, pointing to the main README.

  Write `CHANGELOG.md` with a `## 0.1.0` entry: parser, HTML layer, 8 lint rules, output formats.
- [ ] **Step 3:** Run `cargo package --workspace --exclude xtask --allow-dirty` (or `cargo publish --dry-run --workspace --exclude xtask`). Expected: three `.crate` files. Then run `cargo package -p <each> --list` and confirm no `corpus/`, `docs/`, `.superpowers/` or fixture files with personal data. If Cargo can't resolve the unpublished sibling crates, package `blade-syntax` alone, `--list` the other two, and record a ruling.
- [ ] **Step 4:** Run `cargo test --workspace` and `cargo +1.85 check --workspace --all-targets`. Expected: pass.
- [ ] **Step 5:** Commit `chore: prepare crates for 0.1.0`.

### Task 3: Release builds with `dist`

**Files:** Create `dist-workspace.toml` and `.github/workflows/release.yml` (generated by dist). Modify `xtask/Cargo.toml` (`[package.metadata.dist] dist = false`).

- [ ] **Step 1:** Install dist from crates.io: `cargo install cargo-dist --locked` (0.30.x or newer). Then write `dist-workspace.toml`:
  ```toml
  [workspace]
  members = ["cargo:."]

  [dist]
  cargo-dist-version = "<installed version>"
  ci = "github"
  installers = ["shell", "powershell", "npm", "homebrew"]
  targets = ["aarch64-apple-darwin", "x86_64-apple-darwin", "aarch64-unknown-linux-gnu", "x86_64-unknown-linux-gnu", "x86_64-pc-windows-msvc"]
  unix-archive = ".tar.gz"
  windows-archive = ".zip"
  npm-package = "blade-rs"
  tap = "roderio/homebrew-tap"
  publish-jobs = ["homebrew", "npm"]
  install-path = "CARGO_HOME"
  install-updater = false
  ```
  Key names are checked against `dist --help` / the dist book for the installed version. Any key that changed gets a ruling.
- [ ] **Step 2:** Run `dist generate` to write `release.yml`. Run `yamlcheck` on it.
- [ ] **Step 3:** Run `dist plan`. Expected:
  - only `blade-cli` artifacts, holding the `blade` binary, for the 5 targets;
  - installers `blade-cli-installer.sh`, `blade-cli-installer.ps1`, the npm package `blade-rs`, and a Homebrew formula;
  - a `.sha256` for each archive;
  - no `xtask` or `blade-wasm`.
- [ ] **Step 4:** Build for the host: `dist build --artifacts=local --target x86_64-pc-windows-msvc`. Unzip the archive into the scratchpad and run `blade.exe --version`. Expected: `blade 0.1.0`.
- [ ] **Step 5:** Commit `build: release binaries and installers with dist`.

### Task 4: `blade-wasm` crate

**Files:** Create `crates/blade-wasm/{Cargo.toml,src/lib.rs}`. Modify `crates/blade-syntax/src/debug.rs` (add `pub fn tree(node: &SyntaxNode) -> String`). Tests: `crates/blade-syntax/tests/parse.rs` and in `blade-wasm`.

**Interfaces:**
- `blade_syntax::debug::tree(node)`: an indented tree with one element per line. Nodes print as `KIND@start..end`; tokens as `KIND@start..end "text"` (text `{:?}`-escaped). Two spaces per level.
- `blade-wasm` (`crate-type = ["cdylib", "rlib"]`, `publish = false`, `[package.metadata.dist] dist = false`). It depends on `blade-syntax`, `blade-lint` and `wasm-bindgen = "=<version>"`.
  - Plain Rust functions, testable natively:
    - `pub fn lint_json(text: &str) -> String`: a JSON array of `{rule, severity, message, line, column, end_line, end_column, start, end}`, where `start`/`end` are **UTF-16 offsets**. Build the JSON with `serde_json`.
    - `pub fn tree_text(text: &str) -> String`
  - `#[wasm_bindgen]` wrappers: `lint`, `tree`, `version` (returns `CARGO_PKG_VERSION`).

- [ ] **Step 1: Failing tests:**
  - `blade-syntax` `debug_tree_is_indented`: `tree(&parse("{{ $x }}").syntax())` == `"ROOT@0..8\n  ECHO@0..8\n    ECHO_OPEN@0..2 \"{{\"\n    PHP@2..6 \" $x \"\n    ECHO_CLOSE@6..8 \"}}\"\n"`.
  - `blade-wasm` `lint_json_has_positions`: `lint_json("@if($a)")` parses as JSON. Entry 0 has `rule` `"syntax"`, `line` 1, `column` 1, `start` 0, `end` 3.
  - `blade-wasm` `ranges_are_utf16_offsets`: `lint_json("é👋 @if($a)")`: entry 0 has `start` == 4 (`é` is 1 code unit and `👋` is 2, then a space), and `end` == 7.
- [ ] **Step 2:** Run. Expected: FAIL.
- [ ] **Step 3:** Implement.
  - Pick the newest `wasm-bindgen` whose crate builds on the stable toolchain for `wasm32-unknown-unknown`, and pin it with `=`.
  - Run `rustup target add wasm32-unknown-unknown`, then `cargo build -p blade-wasm --target wasm32-unknown-unknown --release`.
  - Check `cargo +1.85 check -p blade-wasm`. If its dependencies need newer Rust, exclude it from the MSRV CI job with `--exclude blade-wasm` and record a ruling.
- [ ] **Step 4:** Run `cargo test --workspace`. Expected: PASS.
- [ ] **Step 5:** Commit `feat(wasm): blade-wasm bindings for the playground`.

### Task 5: Playground page

**Files:** Create `playground/{index.html,app.js,style.css,sample.blade.php}` and an `xtask playground` subcommand in `xtask/src/main.rs` (+ `xtask/src/playground.rs`). Modify `.gitignore` (`/playground/pkg`). Create `.claude/launch.json` (a static server for `playground/`).

**Interfaces:** `cargo xtask playground`:
1. Run `cargo build -p blade-wasm --release --target wasm32-unknown-unknown`.
2. Check that `wasm-bindgen --version` equals the locked `wasm-bindgen` crate version (from `Cargo.lock`). On a mismatch, fail with the exact `cargo install wasm-bindgen-cli --version <v> --locked` command.
3. Run `wasm-bindgen --target web --no-typescript --out-dir playground/pkg target/wasm32-unknown-unknown/release/blade_wasm.wasm`.

**Page:**
- An editor (textarea, monospace, tab inserts a tab) prefilled from `sample.blade.php`: a short realistic template with an unclosed `@if`, a `<form method="PUT">` and a `{!! $bio !!}`.
- A results panel with two tabs, **Problems** (default) and **Syntax tree**, plus a header showing `blade <version>` and links to the repo and the rules doc.
- Re-lint about 150 ms after typing stops. Clicking a problem selects its range in the editor (UTF-16 `start`/`end`) and focuses it.
- No external requests, fonts or CDNs. Light and dark theme via `prefers-color-scheme`. Load the `frontend-design` skill before writing the page.

- [ ] **Step 1: Test:** `xtask` unit test `wasm_bindgen_version_from_lock`: given a `Cargo.lock` snippet with `name = "wasm-bindgen"\nversion = "0.2.X"`, the parser returns `0.2.X`. Run it and see it FAIL, then implement `xtask playground`.
- [ ] **Step 2:** Install the CLI (`cargo install wasm-bindgen-cli --version <v> --locked`) and run `cargo xtask playground`. Expected: `playground/pkg/blade_wasm.js` and `blade_wasm_bg.wasm` exist.
- [ ] **Step 3:** Write the page. Serve `playground/` with the launch config and open it in the browser pane. Expected:
  - the sample shows exactly 3 problems (syntax, form-method, raw-echo);
  - clicking one selects the right text, including after inserting `👋` at the top;
  - fixing the `@if` removes that problem;
  - the tree tab shows the indented tree;
  - the console has no errors.

  Take a screenshot for the user.
- [ ] **Step 4:** Commit `feat(playground): browser playground`.

### Task 6: Composer package

**Files:**
- Create `composer.json` (repo root), `bin/blade`, `php/BladeBinary.php` and `php/tests/run.php`.
- Modify `.gitattributes` (`export-ignore` for everything except `composer.json`, `bin/`, `php/` minus `php/tests/`, `LICENSE-*`, `README.md`).
- Modify `.github/workflows/ci.yml` (a `composer` job).

**Interfaces (`php/BladeBinary.php`, `final class BladeBinary`, static methods):**
- `target(string $os, string $machine): ?string`. `PHP_OS_FAMILY` and `php_uname('m')` map to:
  - `Linux` + `x86_64`/`amd64` → `x86_64-unknown-linux-gnu`
  - `Linux` + `aarch64`/`arm64` → `aarch64-unknown-linux-gnu`
  - `Darwin` + `x86_64` → `x86_64-apple-darwin`
  - `Darwin` + `arm64` → `aarch64-apple-darwin`
  - `Windows` + `AMD64`/`x86_64` → `x86_64-pc-windows-msvc`
  - anything else → `null`
- `asset(string $target): string`: `blade-cli-{target}.zip` for Windows, `blade-cli-{target}.tar.gz` otherwise. Confirm the names against `dist plan`.
- `url(string $version, string $asset): string`: `https://github.com/roderio/blade-rs/releases/download/v{version}/{asset}`.
- `version(): ?string`: `Composer\InstalledVersions::getPrettyVersion('roderio/blade-rs')` with the leading `v` stripped. Returns `null` when that class is missing or the version isn't `\d+\.\d+\.\d+` (a dev install).
- `verify(string $file, string $sha256Line): bool`: the line is `<hex>  <name>`.
- `binaryPath(): string`: `BLADE_BINARY` env if set. Otherwise `__DIR__/../.cache/{version}/blade[.exe]`, downloaded on first use. Download and extract to a temp dir, verify, then `rename` into place. On any failure, delete the temp dir and throw with a message naming the URL.
- `run(array $argv): int`: `proc_open([$binary, ...args], [STDIN, STDOUT, STDERR], $pipes)` and return the exit code. On a thrown error, print `blade: <message>` to STDERR and return 2.

- [ ] **Step 1: Failing tests** in `php/tests/run.php` (plain PHP, `assert`-style helper, exits non-zero on failure):
  - `maps_targets` (every row above, plus `FreeBSD` → null)
  - `asset_and_url`
  - `verify_accepts_matching_and_rejects_other`
  - `checksum_mismatch_leaves_nothing` (a fake download dir: verify fails → no `.cache/<v>/blade` and no temp dir left)
  - `exit_code_passes_through` (`BLADE_BINARY=target/debug/blade(.exe)`, running `lint` on a temp file with `@if($a)` returns 1, and `--version` returns 0)
  - `dev_version_explains` (with no installed version and no `BLADE_BINARY`, `run` returns 2 and the message mentions `BLADE_BINARY` and tagged releases)

  Run `php php/tests/run.php`. Expected: FAIL.
- [ ] **Step 2:** Implement. `composer.json`:
  - `"name": "roderio/blade-rs"`, `"type": "library"`, `"bin": ["bin/blade"]`
  - `"require": {"php": ">=8.1", "composer-runtime-api": "^2.2"}`
  - license `["MIT", "Apache-2.0"]`, description, keywords, homepage
- [ ] **Step 3:** Run `cargo build -p blade-cli` and then `php php/tests/run.php`. Expected: PASS. Run `php -l` on every PHP file.
- [ ] **Step 4:** CI `composer` job: `shivammathur/setup-php@v2` (PHP 8.1), `dtolnay/rust-toolchain@stable`, `cargo build -p blade-cli`, `composer validate --strict`, `php php/tests/run.php`. Run `yamlcheck`.
- [ ] **Step 5:** Commit `feat(composer): roderio/blade-rs launcher`.

### Task 7: GitHub Action and Pages workflow

**Files:** Create `action.yml` (repo root), `.github/workflows/playground.yml`, `.github/workflows/action-test.yml` and `.github/action-fixture/{ok.blade.php,bad.blade.php}`.

- **`action.yml`** (composite; `branding: {icon: check-circle, color: red}`):
  - inputs: `version` (default `latest`), `args` (default `lint --format github`).
  - **Install step:** a Unix step (`runner.os != 'Windows'`, bash) and a Windows step (pwsh). Each runs the dist installer from `https://github.com/roderio/blade-rs/releases/latest/download/…` (latest) or `…/releases/download/v$VERSION/…`, passing the version through `env:`. Then it appends the install dir to `$GITHUB_PATH`.
  - **Run step:** `blade $BLADE_ARGS`, with `BLADE_ARGS: ${{ inputs.args }}` in `env:`.
- **`playground.yml`:**
  - on push to `main` touching `crates/**`, `playground/**` or `xtask/**`, plus `workflow_dispatch`
  - permissions `contents: read`, `pages: write`, `id-token: write`
  - concurrency group `pages`
  - steps: rust stable + the wasm32 target, install `wasm-bindgen-cli` (the locked version, via `taiki-e/install-action` or `cargo install --locked`), `cargo xtask playground`, `actions/upload-pages-artifact` (path `playground`), `actions/deploy-pages`. Use the current major versions.
- **`action-test.yml`:** on `release: published` and `workflow_dispatch`, matrix ubuntu/macos/windows:
  - `uses: ./` with `args: lint .github/action-fixture/ok.blade.php` must pass;
  - a second step with `bad.blade.php` and `continue-on-error: true`, plus a check that its outcome was `failure`.

- [ ] **Step 1:** Write the files. Run `yamlcheck` on all three. Run `grep -n '\${{ inputs' action.yml` and confirm every hit is in an `env:` block, never in a `run:` line.
- [ ] **Step 2:** Check the installer file names and install dir in `action.yml` against `dist plan` and the generated installer scripts.
- [ ] **Step 3:** Commit `ci: github action and playground deployment`.

### Task 8: Docs

- [ ] **Step 1:** README:
  - an **Install** section: `cargo install blade-cli`, `npm i -D blade-rs` / `npx blade-rs lint`, `brew install roderio/tap/blade-cli`, `composer require --dev roderio/blade-rs` (`vendor/bin/blade lint resources/views`), and the shell/PowerShell one-liners;
  - a **GitHub Action** example;
  - the playground link `https://roderio.github.io/blade-rs/`;
  - the status line set to v0.1.0.

  Note "available after the v0.1.0 release" until Part B finishes.
- [ ] **Step 2:** Create `RELEASING.md` (for maintainers):
  - bump the version and changelog, `cargo test`, tag `vX.Y.Z`, push the tag;
  - what each workflow does;
  - the secrets needed (`NPM_TOKEN`, `HOMEBREW_TAP_TOKEN`), and that they're added by the maintainer;
  - crates.io publish order (syntax → lint → cli);
  - Packagist auto-updates via its GitHub hook.
- [ ] **Step 3:** Create `docs/how-it-works/05-distribution.md`: dist and what it generates, the Composer launcher and why it isn't a plugin, the Action, the WASM build and the UTF-16 offset conversion.
- [ ] **Step 4:** Commit `docs: install, releasing and distribution`.

### Task 9: Final review of Part A

- [ ] A whole-branch review (most capable model) over Part A against this plan, its Review Focus, and the spec. Fix Critical/Important findings with RED→GREEN tests; ledger the minors. Then report to the user and ask for the go-ahead on Part B.

---

## Part B: publishing (each step: ask, wait for a clear yes, then act)

Each step below starts with a one-line question to the user that names exactly what becomes public. Nothing runs until the answer is yes. Steps the user must do themselves are marked **(user)**. Claude gives the exact command or URL and waits for "done".

- [ ] **B1. GitHub repo.**
  - Ask: "Create public repo `roderio/blade-rs` and push `main`?"
  - Then: `gh repo create roderio/blade-rs --public --source . --push --description "Fast, Node-free Laravel Blade parser and linter, written in Rust"`.
  - Then enable discussions and private vulnerability reporting, and add topics `laravel,blade,rust,linter,php`.
  - Verify that CI goes green on GitHub, including the corpus job.
- [ ] **B2. Homebrew tap.** Ask: "Create public repo `roderio/homebrew-tap`?" Then `gh repo create roderio/homebrew-tap --public --add-readme --description "Homebrew formulae for blade-rs"`.
- [ ] **B3. Secrets (user).**
  - The user creates an npm automation token and a fine-grained GitHub token with Contents read/write on `roderio/homebrew-tap` only.
  - They then run `gh secret set NPM_TOKEN -R roderio/blade-rs` and `gh secret set HOMEBREW_TAP_TOKEN -R roderio/blade-rs`, pasting each token at the prompt.
  - Claude only checks the secret names exist: `gh secret list -R roderio/blade-rs`.
- [ ] **B4. Pages.**
  - Ask: "Enable GitHub Pages (built by Actions) for the playground?"
  - Then: `gh api -X POST repos/roderio/blade-rs/pages -f build_type=workflow`, and run the `playground` workflow.
  - Verify: open `https://roderio.github.io/blade-rs/` in the browser pane and check that the sample shows 3 problems.
- [ ] **B5. Release v0.1.0.**
  - Ask: "Tag and push `v0.1.0`? This publishes binaries, the npm package `blade-rs` and the Homebrew formula."
  - Then: `git tag v0.1.0 && git push origin v0.1.0`, and watch the `release` workflow.
  - Verify: the GitHub Release has 5 archives, checksums and installers; `npm view blade-rs version` is `0.1.0`; the formula is in the tap; `action-test` passes on 3 OSes.
- [ ] **B6. crates.io (user + Claude).**
  - The user runs `cargo login` themselves.
  - Ask: "Publish `blade-syntax`, `blade-lint`, `blade-cli` 0.1.0 to crates.io? This can't be undone, only yanked."
  - Then run `cargo publish -p` in that order.
  - Verify: `cargo install blade-cli` in a scratch `CARGO_HOME` gives `blade 0.1.0`.
- [ ] **B7. Packagist (user).**
  - The user signs in at packagist.org, submits `https://github.com/roderio/blade-rs`, and enables the GitHub hook.
  - Verify in a scratch dir: `composer require --dev roderio/blade-rs`, `vendor/bin/blade --version` prints `blade 0.1.0`, and the binary is cached.
- [ ] **B8. End-to-end on this machine.** Run `npx blade-rs --version`, the PowerShell installer into a scratch dir, and the Composer install from B7. Each prints `blade 0.1.0`. Remove the README's "after the release" notes. Ask before pushing that commit.
- [ ] **B9. Not in this plan:** launch posts (Laravel News, r/laravel, r/rust, This Week in Rust) and the Mago discussion. The next session picks them up from the playbook, each with its own OK.
