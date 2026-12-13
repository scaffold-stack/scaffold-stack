# Changelog

All notable changes to **stacksdapp** are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).


## [0.2.7] — 2026-12-13

`stacksdapp` and `stacksdapp-scaffold` are **0.2.7**, and `stacksdapp-deployer` is **0.2.5**. `stacksdapp-process-supervisor` stays at 0.2.3, codegen at 0.2.2, and parser, shell, and watcher at 0.2.0.

### Fixed

- A project created with 0.2.5 or earlier could not use Clarity 7 after `stacksdapp upgrade`. Upgrade reinstalled the project's own package versions, so `generate` and `test` failed with `epoch field invalid` (`@stacks/clarinet-sdk` 3.x), and a testnet or mainnet deploy was rejected because `@stacks/transactions` 7.6 publishes a contract with no version set as Clarity 4. `upgrade` now raises Stacks packages older than the template with `npm install`: `@stacks/clarinet-sdk` 4.3.0, `@stacks/transactions` 7.8.0, and `vitest-environment-clarinet` ^4 in `contracts/`, and `@stacks/clarinet-sdk` 4.3.0, `@stacks/transactions` ^7.8.0, `@stacks/common`, `@scure/bip32`, and `@scure/bip39` in `frontend/`. Newer versions and specs it cannot compare (tags, URLs, `workspace:`) are left alone, and each package stays in the section the project lists it in.
- `deploy` stops before signing when it would load an `@stacks/transactions` older than 7.8 for a Clarity 7 contract, and says to run `stacksdapp upgrade`.

### Upgrading from 0.2.5 or earlier

1. `cargo install stacksdapp` and Clarinet 4.3 or newer.
2. `stacksdapp upgrade`.
3. Set `clarity_version = 7` and `epoch = "4.1"` for each contract in `contracts/Clarinet.toml`, then `stacksdapp check && stacksdapp generate && stacksdapp test`.

`upgrade` does not replace `frontend/src/lib/devnet.ts`. Copy it from a new project to get the 0.2.6 devnet error reporting.

---

## [0.2.6] — 2026-12-13

Stacks 4.1 (SIP-046) activated on testnet at burn block 45,300 and on mainnet at Bitcoin block 979,500. A node in epoch 4.1 accepts a new contract only as Clarity 7, sent without a version.

`stacksdapp` and `stacksdapp-scaffold` are **0.2.6**, `stacksdapp-deployer` is **0.2.4**, and `stacksdapp-process-supervisor` is **0.2.3**. Codegen stays at 0.2.2. Parser, shell, and watcher stay at 0.2.0.

### Upgrading

- Run `cargo install stacksdapp` and install Clarinet 4.3 or newer: `brew install clarinet` on Apple Silicon and Linux, or a release binary from https://github.com/stx-labs/clarinet/releases (Homebrew builds from source on Intel Macs).
- In an existing project, set `clarity_version = 7` and `epoch = "4.1"` for each contract in `contracts/Clarinet.toml` before deploying it to testnet or mainnet, then run `stacksdapp check && stacksdapp test`. `stacksdapp doctor` lists the contracts that still need it. A project created with 0.2.5 or earlier also needs newer Stacks packages, which `stacksdapp upgrade` raises from 0.2.7 on.
- Because these are patch releases, `cargo install stacksdapp@0.2.5` without `--locked` now resolves the new libraries and behaves like 0.2.6.

### Changed

- **Clarinet 4.3.0 or newer is required.** `check`, `deploy`, and `stacksdapp dev` (devnet) exit with code 3 on an older Clarinet, and `doctor` reports it as a failure. Clarinet 4.3 runs stacks-node and stacks-signer 4.1.0 on devnet, with epoch 4.1 at burn 170.
- New projects and `stacksdapp add` default to Clarity 7 with `epoch = "4.1"`. `--clarity-version 4|5|6` still works for simnet tests, and `add` warns that those versions cannot be deployed.
- Contract templates use `@stacks/clarinet-sdk` 4.3.0, `@stacks/transactions` 7.8.0, and `vitest-environment-clarinet` 4. The frontend template uses `@stacks/clarinet-sdk` 4.3.0 (ABI export reads Clarity 7) and `@stacks/transactions` 7.8.0, and lists `@scure/bip32`, `@scure/bip39`, and `@stacks/common` as its own dependencies.
- Devnet deploy reads the epoch schedule from the running node and waits for each contract's epoch, so Clarity 7 waits for epoch 4.1.
- `stacksdapp dev` no longer patches Clarinet's node config, pins stacks-node 4.0.5, stakes devnet wallets, or mines Bitcoin blocks itself. Those workarounds were for Clarinet older than 3.26. A `Devnet.toml` that still pins an official stacks-node or stacks-signer image older than 4.1.0 has that line removed.
- `doctor` lists contracts below Clarity 7.
- New projects no longer write `[repl.analysis]` with `check_checker` into `Clarinet.toml`. Clarinet 4 removed check_checker and ignores that section with a warning on every run; Clarinet's default lints apply.
- The bundled agent skill covers Clarity 7, the epoch 4.1 deploy rules, and the three-terminal devnet flow. It no longer recommends the unused `--auto-deploy` flag.

### Fixed

- Testnet and mainnet deploys failed after Stacks 4.1: the direct broadcast sent a versioned publish naming Clarity 6, which epoch 4.1 rejects. Clarity 7 contracts now go out as an unversioned publish.
- `deploy --wait-confirm` on testnet or mainnet recorded the block height of a local devnet (or 0) in `deployments.json`. It now reads the tip from the network it deployed to.
- On devnet, a contract call that returned `(err …)` showed as `success` in the frontend, because without stacks-api or a node tx index the status came only from the sender nonce. The devnet frontend now replays recent blocks on the node (`/v3/blocks/replay`) to read each result, so an abort shows the error, as on testnet. Devnet writes set the nonce from the node, so the browser no longer logs 404s from Hiro API routes that devnet does not run. Devnet RPC calls from the frontend time out after 15 seconds, so a stalled request is retried instead of leaving a status on pending.
- Devnet writes from the frontend set a fixed 0.1 STX fee instead of asking the node's fee estimator. The estimator can be unavailable on a young chain (its fallback asks a Hiro API devnet does not run) or slow under load, and either failed the call before broadcast.
- The SIP-009 template no longer triggers Clarinet's `unused_binding` lint on `get-token-uri`, whose `token-id` parameter the trait requires.
- Install hints for a missing Clarinet no longer suggest `cargo install clarinet` (that crate is an empty placeholder). They point to Homebrew or the Clarinet release binaries.
- `deploy` checks the target node's epoch (`/v2/pox`) and, in epoch 4.1, stops before signing when a contract is below Clarity 7. The message names each contract and the change to make. If the node cannot be reached, testnet and mainnet still require Clarity 7, since both are past 4.1.

### Removed

- `stacksdapp-process-supervisor` no longer exports `strip_pox5_node_fields`, `coinbase_address_from_block`, or `optimize_devnet_toml_for_fast_boot_with`, which served the removed pre-3.26 Clarinet workarounds. The `stacksdapp` CLI never called them.

---

## [0.2.5] — 2026-11-01

`stacksdapp` and `stacksdapp-scaffold` are **0.2.5**. `stacksdapp-deployer` is **0.2.3**. `stacksdapp-process-supervisor` is **0.2.2**. Codegen stays at 0.2.2. Parser, shell, and watcher stay at 0.2.0.

### Fixed

- `stacksdapp clean` removes generated files and, when a local devnet is running, restores that chain to Clarinet's snapshot so the next deploy uses the current contract name. The devnet process stays up. Clean waits until Stacks is mining again, and restarts only the signer if the tip does not move. When no devnet is running, clean still deletes the local cache so the next `stacksdapp dev` starts fresh. `stacksdapp dev` still stops leftover containers when it starts.
- A contract name that is not on chain is deployed as-is. Auto-version only steps forward (`counter-v2` to `counter-v3`) when that exact name is already deployed. Deploy waits for a Stacks block before it restarts any container.

---

## [0.2.4] — 2026-11-01

Released on crates.io.

`stacksdapp` and `stacksdapp-scaffold` are **0.2.4**. `stacksdapp-codegen` and `stacksdapp-deployer` are **0.2.2**. `stacksdapp-process-supervisor` is **0.2.1**. Parser, shell, and watcher stay at 0.2.0.

### Changed

- `stacksdapp dev` with no network flag is only Clarinet's devnet in that terminal. It does not start Next.js, watch contracts, or deploy.
- `stacksdapp dev --network devnet` starts the Next.js app against a chain that is already running. `--network testnet` and `--network mainnet` stay frontend-only.
- `--auto-deploy` and `--keep-state` are accepted and ignored. Deploy with `stacksdapp deploy --network devnet`. Reset local chain cache with `stacksdapp clean`.
- On devnet the debug UI says **Choose Wallet** and lists the funded accounts from `Devnet.toml`. Testnet and mainnet still use **Connect Wallet** (Leather or Xverse).
- Redeploy auto-versions a name that is already on chain (`counter` → `counter-v2`) on devnet as well as testnet and mainnet. Devnet chain state survives a toolchain restart. `--no-auto-version` fails instead of renaming.
- Clarinet older than 3.26 is pointed at stacks-node and stacks-signer 4.0.5, keeps Clarinet's devnet sBTC settings, stakes the devnet wallets before the next PoX reward cycle, and mines a Bitcoin block when the chain has been quiet. Clarinet 3.26 and newer run their own devnet. Testnet and mainnet are unchanged.

### Fixed

- Devnet debug UI reads and writes go through the local stacks-node. The browser uses the Next.js `/devnet-node` rewrite to `127.0.0.1:20443`.
- A devnet deploy no longer stops on `ContractAlreadyExists` and then skips the contract. The name is versioned before broadcast.

---

## [0.2.3] — 2026-10-03

Released on crates.io. Git tag **`v0.2.3`**.

`stacksdapp` and `stacksdapp-scaffold` are **0.2.3**. `stacksdapp-codegen` and `stacksdapp-deployer` are **0.2.1**. Parser, shell, watcher, and process-supervisor stay at 0.2.0.

### Added

- `stacksdapp remove NAME` drops the Clarinet contract entry, the `.clar` file, its test, and that key in `deployments.json`, then regenerates bindings.
- `readClarity` decodes read-only results to plain `{ ok, value }` values, including nested responses, options, lists, and buffers. New projects get it from the frontend template, and the same file is packaged inside the codegen crate.

### Changed

- Wallet calls use `postConditionMode: deny` only when post-conditions are passed. Hooks forward that second argument. The devnet signer still always denies.
- A lone auto-versioned contract keeps its TypeScript names (`counter-v2.clar` still exports `useCounter_*`) while `getContractId` uses the on-chain name. If `counter` and `counter-v2` both exist, the versioned file keeps `useCounterV2_*`.
- After a successful testnet or mainnet deploy, `frontend/.env.production` receives `NEXT_PUBLIC_NETWORK` when that key is absent. An existing value is left alone.
- `doctor` requires Clarinet 3.23+ for Clarity 6. Clarinet 3.21–3.22 still says 3.23+ is recommended.
- `reqwest` is built with rustls, so the CLI does not link OpenSSL.
- Linux release binaries build on `ubuntu-22.04` (glibc 2.35) so they start on Debian 12 and Ubuntu 22.04.
- Bundled agent skill docs cover `as-contract?` with an allowance, `stacksdapp remove`, decoded reads, post-conditions, and stable hook names.

### Fixed

- `stacksdapp check` answers Clarinet’s `Overwrite?` prompt.
- Generated debug UI no longer imports `@/components/Message`, and its footer style is valid in the Tera template.

---

## [0.2.2] — 2026-08-27

Released on crates.io and GitHub Releases; git tag **`v0.2.2`**.

### Added

- Pre-built release binaries on GitHub Releases (`aarch64-apple-darwin`, `x86_64-apple-darwin`, `x86_64-unknown-linux-gnu`).

### Changed

- Expanded SIP-010 and SIP-009 template bootstrap tests to cover all public and read-only functions (`set-token-uri`, `set-base-uri`, owner-only rejection, sold-out cap).
- Release workflow: `macos-15-intel` runner for `x86_64-apple-darwin` builds.

---

## [0.2.1] — 2026-08-15

Released on crates.io and GitHub Releases; git tag **`v0.2.1`**.

### Fixed

- `stacksdapp init` npm dependency mismatch when adopting existing Clarinet projects (aligns `contracts/package.json` with Clarinet SDK expectations).

---

## [0.2.0] — 2026-08-11

Released on crates.io and GitHub Releases; git tag **`v0.2.0`**. Milestone 1 release.

### Added

- Stable CLI exit codes via typed `CliError` (`thiserror`): `2` project not found, `3` prerequisite/doctor, `4` user aborted, `5` validation, `6` type-check, `7` tests, `8` deploy, `10` generate.
- New crate **`stacksdapp-shell`**: shared `-v` / `-q` / `--color` / `--json` output, project-root discovery, and spinner-safe `println_human_safe`.
- Global flags: `-v` / `-vv…`, `-q`, `--color auto|always|never`, `--json`, `--root` (`STACKSDAPP_ROOT`).
- Project root walk-up via `stacksdapp.toml` or `contracts/Clarinet.toml`.
- `stacksdapp completions <shell>` (alias `com`) for bash, zsh, fish, powershell, elvish.
- `doctor --strict` — treat warnings as failures (exit `3`).
- `clean --force` — skip confirmation prompt.
- `deploy -y` / `--yes` — non-interactive deploy and Clarinet fee prompts.
- GitHub Actions **Release** workflow (multi-target binaries + GitHub Release on `v*` tags).
- CI: Clarinet pin **3.23.1**, `cargo clippy`, `verify-e2e.sh`, audit-fix regression checks, frontend build/typecheck, and smoke integration (`scripts/ci-smoke.sh`).
- `scripts/check-versions.sh`, `CONTRIBUTING.md`, MIT `LICENSE`, and local verify scripts under `scripts/`.
- `--json` success payloads for `new`, `init`, `add`, `deploy`, `dev`, and `upgrade`.
- Parser unit tests, scaffold proptest fuzz on name validation, and init rollback tests.
- Devnet readiness panel: local URL, tip height, and deploy hint after `stacksdapp dev`.
- Devnet deploy waits for Clarinet epoch burn height before broadcasting Clarity 5/6 contracts (epoch 3.4 / burn ≥ 150, epoch 4.0 / burn ≥ 152).
- **Clarity 6** support: new projects default to `clarity_version = 6` (epoch 4.0 / burn ≥ 152 on devnet).
- `stacksdapp add --clarity-version <4|5|6>` for explicit language version when adding contracts (default `6`).
- Devnet deploy success points to the running local app (`http://localhost:3000` or `:3001`) instead of restarting dev.
- **Bundled AI agent skill** — every `stacksdapp new` / `init` project gets `.cursor/skills/scaffold-stacks/` and root `AGENTS.md`; `upgrade` refreshes them. Source: `crates/scaffold/agent-skill-template/`.
- Agent skill expansions: `stacks-docs-index`, `stacks-js`, `stacks-clarinet-docs` reference files for official Stacks docs.
- **SIP-010 / SIP-009 template hardening** — testnet-safe trait handling, mainnet `impl-trait` comments, Clarinet `[[project.requirements]]`, and generated Vitest tests per template.
- Deployer mnemonic blocklist and format validation in `stacksdapp-shell`.
- Devnet chain stall detection and Docker recovery.

### Changed

- `pub.sh` resolves repo root from script path, publishes `stacksdapp-shell`, requires clean git worktree by default (`--allow-dirty` opt-in).
- README command table: `init`, `doctor`, `upgrade`, `completions`, global flags, exit codes.
- JSON error payloads include `code` and `exit_code`; doctor JSON includes `exit_code`.
- Default scaffold `Devnet.toml`: snapshot-friendly (no PoX stacking orders, explorers off, `bitcoin_controller_block_time = 15_000` for stable Nakamoto block production).
- `stacksdapp dev` starts Clarinet with `--no-dashboard` and `--from-genesis` to avoid snapshot stalls and Clarinet 3.21 / stacks-core 3.4 config skew.
- Devnet deploy uses `@stacks/transactions` v7 `broadcastTransaction` against stacks core (`:20443`) instead of removed `broadcastRawTransaction`.
- Devnet node readiness and deploy confirmation poll stacks core (`:20443`), not stacks-api alone.
- **Clarinet 3.23+** required (`doctor` check, CI smoke, template lockfiles for `@stacks/clarinet-sdk` 3.23.1).
- Workspace crate versions aligned to `0.2.0`.

### Fixed

- `doctor` returns meaningful non-zero exit when checks fail (was always `0`).
- `new` / `add` reject path traversal, absolute paths, and invalid Clarity identifiers.
- Devnet Node broadcast no longer passes private keys on argv (stdin payload).
- False `REDEPLOYMENT REQUIRED` when `deployments.json` is empty or `network=""`.
- JSON mode avoids double-printing error objects.
- Production audit remediation: deploy dry-run snapshot/restore, fail-closed txid parsing, init/add rollback, quiet/json output in deploy UI and watcher, partial deploy state recovery (devnet + remote Clarinet apply).
- Testnet deploy no longer hangs after broadcast — exit Clarinet once all contracts are in the mempool when confirmation is not required.
- `defaults.network` validation from `stacksdapp.toml`; invalid values rejected at CLI dispatch.
- Human error output uses `{e:#}` instead of Debug formatting.
- `reorder_clarinet_toml` restores `Clarinet.toml` on deploy pipeline failure.
- **Devnet boot:** auto-answer Clarinet snapshot “continue? (y/N)” prompt; strip incompatible `pox_5_*` keys from generated `Stacks.toml`; fail fast when stacks-node container exits; stop stale Clarinet Docker on `dev` and `clean`.
- **Devnet UX:** spinner no longer corrupted by Clarinet/codegen logs (`STACKSDAPP_QUIET`, stdout lock); wait for sustained tip advancement before “ready”.
- **Devnet deploy:** epoch-gated publishes no longer accepted to mempool then left unmined; skip re-broadcast when contract already on core; reject broadcast API error responses; omit misleading Hiro explorer link on devnet success.
- Pre-commit mnemonic guard logs loudly when bypass env is active.
- `stacksdapp dev --json` emits payload when frontend is ready.
- Deployer distinguishes broadcast vs confirmed success messaging.

---

## [0.1.9] — 2026-07-05

Released on crates.io; git tag **`v0.1.9`** (2026-07-06).

### Added

- `stacksdapp dev --auto-deploy` — deploy contracts once local devnet is ready.
- Devnet chain health monitoring and prefixed dev logs.
- Contract ABI caching (`contracts/.cache/`) to skip redundant `initSimnet` runs during `generate`.
- `npm ci` in `generate` when `package-lock.json` exists.
- Committed `contracts/package-lock.json` in scaffold template for reproducible installs.
- Devnet mnemonic safety warning in CLI output.

### Changed

- **Clarinet 3.21+** required (`doctor` check and template alignment).
- Frontend template updated for Clarinet SDK 3.21 (`@stacks/clarinet-sdk`).
- Run Next.js and Vitest via `node` to avoid `.bin` permission errors.
- Bump workspace crates: `stacksdapp-codegen` 0.1.6, `stacksdapp-deployer` 0.1.4, `stacksdapp-process-supervisor` 0.1.6, `stacksdapp-scaffold` 0.1.8.

### Fixed

- Treat transient tx poll 404s as pending instead of hard errors.
- Node modules unload fix during generate.

---

## [0.1.8] — 2026-05-17

### Added

- Frontend Vitest runs in `stacksdapp test` (`vitest run --passWithNoTests`).
- Vercel deployment config for frontend template (`vercel.json`, `public/` directory).
- Pinned `package-lock.json` in frontend template.
- Hiro API key support via `getReadOnlyNetwork` (`@stacks/network` v7).

### Changed

- Migrate frontend to **`@stacks/network` v7** and **`@stacks/transactions` v7**.
- Wallet provider simplified to Jotai-based sync (removed unused `WalletContext`).
- Consistent `stacksdapp` branding in CLI messages, codegen hints, and dev supervisor output.
- README clone path and codegen template docs corrected.
- MIT `LICENSE` file committed (removed from `.gitignore`).

---

## [0.1.7] — 2026-05-03

### Added

- Branded CLI banner (FIGlet-style `stacks` / `dapp` wordmark, boxed tagline).
- `.githooks/pre-commit` — blocks likely mnemonic commits in `Testnet.toml` / `Mainnet.toml` (override via env).
- Colored init/upgrade step output.

### Changed

- Extended `--help` with examples and clearer command descriptions.
- Root `.gitignore` narrowed to generated Clarinet settings only.

---

## [0.1.6] — 2026-05-02

### Added

- **`stacksdapp init`** — adopt an existing Clarinet project (adds frontend, bindings, debug UI).
- **`stacksdapp upgrade`** — refresh deps and regenerate bindings non-destructively.
- **`stacksdapp generate --watch`** — regenerate bindings on `.clar` changes.
- Debug UI: transaction status, errors, and explorer links for contract writes.
- Generated hooks poll transaction lifecycle after write calls.
- Optional Hiro API key headers for read-only Stacks calls (`NEXT_PUBLIC_HIRO_API_KEY`).
- Complex ABI argument JSON handling in debug UI.
- Mainnet deploy confirmation prompt (interactive safety gate).

### Changed

- `init` normalizes root Clarinet layout and shows npm install progress spinners.
- `scaffold.config.ts` validates `NEXT_PUBLIC_NETWORK`; network badge reads from validated config.
- Dev runtime: supervised child processes, debounced watcher codegen, clean Ctrl+C shutdown.

### Fixed

- Deploy safety checks hardened for testnet/mainnet.

---

## [0.1.5] — 2026-04-22

### Added

- **`stacksdapp deploy --dry-run`** — generate deployment plan and fee estimate without broadcasting.
- **`stacksdapp deploy --contract <name>`** — deploy a single contract by name.
- Live npm dependency feedback spinner during scaffold npm installs.

### Changed

- Performance: skip redundant frontend install check in dev; optimize codegen npm install step.

---

## [0.1.4] — 2026-04-22

### Added

- CLI integration test suite and CI workflow.
- Release workflow scaffolding (`bin: release workflow`).
- npm compatibility fixes for generated projects.

### Changed

- Workspace crate versions aligned across `Cargo.toml` files and lockfile.

---

## [0.1.3] — 2026-04-13

Git tag **`v0.1.3`** (2026-04-16).

### Changed

- Support **`@stacks/transactions` 7.4.0**.
- Crates.io version control and dependency pinning across workspace crates.

### Fixed

- Frontend template test fixes.

---

## [0.1.2] — 2026-04-13

### Added

- CLI integration tests (foundation for CI smoke).

### Fixed

- Template test reliability fixes.

---

## [0.1.1] — 2026-04-12

First crates.io-ready release wave.

### Added

- **`stacksdapp doctor`** — prerequisite checks (Rust, Node, Clarinet, Docker, git).
- **`stacksdapp add --template sip010|sip009`** — SIP-010 fungible token and SIP-009 NFT templates.
- Network-aware **`stacksdapp dev --network devnet|testnet|mainnet`** (devnet spins local chain; testnet/mainnet runs frontend only).
- Devnet burner wallet flow in frontend template.
- Responsive header, footer, wallet connect, and debug UI layout.
- `build-tx.mjs` for testnet/mainnet transaction signing.
- Stale deployment warning after `generate` when on-chain state diverges.
- Prefetch Clarinet requirements before devnet starts.
- Per-arg typed inputs in generated debug UI.
- crates.io naming convention (`stacksdapp`, `stacksdapp-scaffold`, etc.).

### Changed

- Flattened `add` command (removed nested subcommand).
- Default deploy network set to **devnet**.
- Next.js 15, `@stacks/clarinet-sdk` v3, `@stacks/connect` v8 in frontend template.
- Default new contracts to **Clarity v4** and `epoch = "latest"`.
- Full README developer guide with network workflows.

### Fixed

- Multi-contract deployment dependency ordering.
- Auto-versioning on testnet/mainnet redeploy conflicts (`counter` → `counter-v2`).
- Devnet deploy stability and stale chain state reset.
- Deployer: node readiness wait, stdin `y` piping to Clarinet, real txid parsing.
- Codegen: Tera filters, read-only call generation, `deployments.json` seeding, hot-reload-safe writes.
- Parser: Clarity ABI type renames (`string-ascii`, `string-utf8`, buffer variant).
- Frontend: wallet connect consistency, read-only API calls, post-condition mode defaults.
- Deploy hang and interactive prompt issues.

---

## [0.1.0] — 2026-03-12

Initial public CLI draft.

### Added

- **`stacksdapp`** binary with core commands:
  - `new` — scaffold monorepo (contracts + Next.js frontend)
  - `dev` — devnet + frontend + file watcher
  - `generate` — parse ABIs and regenerate TypeScript bindings
  - `add` — add Clarity contract
  - `deploy` — deploy to devnet / testnet / mainnet
  - `test` — contract and frontend tests
  - `check` — Clarinet type-check
  - `clean` — remove generated files and devnet state
- Workspace crates: `scaffold`, `parser`, `codegen`, `watcher`, `deployer`, `process_supervisor`.
- Next.js frontend template with wallet connect and generated debug UI.
- Tera templates for `contracts.ts`, `hooks.ts`, `DebugContracts.tsx`.

[Unreleased]: https://github.com/scaffold-stack/scaffold-stack/compare/v0.2.7...HEAD
[0.2.7]: https://github.com/scaffold-stack/scaffold-stack/compare/v0.2.6...v0.2.7
[0.2.6]: https://github.com/scaffold-stack/scaffold-stack/compare/v0.2.5...v0.2.6
[0.2.5]: https://github.com/scaffold-stack/scaffold-stack/compare/v0.2.3...v0.2.5
[0.2.3]: https://github.com/scaffold-stack/scaffold-stack/compare/v0.2.2...v0.2.3
[0.2.2]: https://github.com/scaffold-stack/scaffold-stack/compare/v0.2.1...v0.2.2
[0.2.1]: https://github.com/scaffold-stack/scaffold-stack/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/scaffold-stack/scaffold-stack/compare/v0.1.9...v0.2.0
[0.1.9]: https://github.com/scaffold-stack/scaffold-stack/compare/v0.1.3...v0.1.9
[0.1.3]: https://github.com/scaffold-stack/scaffold-stack/releases/tag/v0.1.3
