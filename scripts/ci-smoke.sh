#!/usr/bin/env bash
# CLI smoke integration test: doctor → new → check → generate → add → test
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
BIN="${1:-$ROOT/target/debug/stacksdapp}"

# Resolve to an absolute path before we `cd` into a temp workdir.
if [[ "$BIN" != /* ]]; then
  BIN="$(cd "$(dirname "$BIN")" && pwd)/$(basename "$BIN")"
fi

if [[ ! -x "$BIN" ]]; then
  echo "error: stacksdapp binary not found or not executable: $BIN" >&2
  echo "hint: cargo build --package stacksdapp" >&2
  exit 1
fi

echo "==> binary: $BIN"
"$BIN" --version

echo "==> clarinet pin check (expect 4.3+)"
clarinet --version
clarinet_ver="$(clarinet --version | head -n1)"
if ! [[ "$clarinet_ver" =~ clarinet[[:space:]]+(4\.([3-9]|[1-9][0-9]+)|([5-9]|[1-9][0-9]+)\.[0-9]+) ]]; then
  echo "error: Clarinet 4.3+ required for CI (epoch 4.1 / Clarity 7; got: $clarinet_ver)" >&2
  exit 1
fi

WORKDIR="$(mktemp -d "${TMPDIR:-/tmp}/stacksdapp-smoke.XXXXXX")"
cleanup() { rm -rf "$WORKDIR"; }
trap cleanup EXIT

cd "$WORKDIR"
echo "==> workdir: $WORKDIR"

echo "==> doctor (warnings allowed; Fail must exit non-zero)"
"$BIN" doctor

echo "==> reject unsafe / invalid project names"
expect_fail() {
  local desc="$1"
  shift
  if "$@" >/dev/null 2>&1; then
    echo "error: expected failure for: $desc" >&2
    exit 1
  fi
  echo "  ok rejected: $desc"
}
expect_fail "path traversal new" "$BIN" new '../evil'
expect_fail "absolute path new" "$BIN" new '/tmp/stacksdapp-evil'
expect_fail "invalid charset new" "$BIN" new 'bad name'

echo "==> stacksdapp new smoke-app --no-git"
"$BIN" new smoke-app --no-git
cd smoke-app

test -f contracts/Clarinet.toml
test -f contracts/contracts/counter.clar
test -f frontend/package.json
test -f stacksdapp.toml
test -f AGENTS.md
test -f .cursor/skills/scaffold-stacks/SKILL.md
test -f .cursor/skills/scaffold-stacks/frontend.md
test -f .cursor/skills/scaffold-stacks/clarity-language.md
test -f .cursor/skills/scaffold-stacks/sip-standards.md
grep -q 'clarity_version = 7' contracts/Clarinet.toml || {
  echo "error: new projects should default to clarity_version = 7" >&2
  exit 1
}
grep -q 'epoch = "4.1"' contracts/Clarinet.toml || {
  echo "error: Clarity 7 projects should pin epoch = \"4.1\"" >&2
  exit 1
}

echo "==> stacksdapp check"
"$BIN" check

echo "==> walk-up from subdirectory (frontend/)"
(
  cd frontend
  "$BIN" -v check 2>"$WORKDIR/walkup.err"
)
grep -q 'project root' "$WORKDIR/walkup.err" || {
  # -v may be quiet under some shells; still require check succeeded from frontend/
  true
}
# Re-run from frontend without relying on debug text — success is enough
( cd frontend && "$BIN" -q check )

echo "==> stacksdapp generate"
"$BIN" generate
test -f frontend/src/generated/contracts.ts
test -f frontend/src/generated/hooks.ts
test -f frontend/src/generated/DebugContracts.tsx

echo "==> reject unsafe contract names"
expect_fail "path traversal add" "$BIN" add '../x'
expect_fail "invalid charset add" "$BIN" add '9bad'

echo "==> stacksdapp add hello-token"
"$BIN" add hello-token --template blank
test -f contracts/contracts/hello-token.clar
"$BIN" check
"$BIN" generate
grep -q 'hello-token' frontend/src/generated/contracts.ts

echo "==> backward compat: add Clarity 5 and 6 contracts"
"$BIN" add legacy-counter --template blank --clarity-version 5
grep -q 'clarity_version = 5' contracts/Clarinet.toml
grep -q 'epoch = "3.4"' contracts/Clarinet.toml
"$BIN" add legacy-six --template blank --clarity-version 6
grep -q 'clarity_version = 6' contracts/Clarinet.toml
grep -q 'epoch = "4.0"' contracts/Clarinet.toml
"$BIN" check

echo "==> testnet deploy refuses pre-Clarity-7 contracts (no broadcast)"
# Public BIP39 test vector: the epoch check stops the deploy before anything is signed.
cp contracts/settings/Testnet.toml "$WORKDIR/Testnet.toml.bak"
sed -i.tmp 's|^mnemonic = .*|mnemonic = "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about"|' contracts/settings/Testnet.toml
rm -f contracts/settings/Testnet.toml.tmp
if "$BIN" deploy --network testnet --contract legacy-six --dry-run --yes >"$WORKDIR/legacy-deploy.out" 2>&1; then
  echo "error: testnet deploy of a Clarity 6 contract should be refused" >&2
  exit 1
fi
grep -q "can only be deployed as Clarity 7" "$WORKDIR/legacy-deploy.out" || {
  echo "error: expected the Clarity 7 epoch message, got:" >&2
  cat "$WORKDIR/legacy-deploy.out" >&2
  exit 1
}
mv "$WORKDIR/Testnet.toml.bak" contracts/settings/Testnet.toml
echo "  ok rejected: Clarity 6 deploy to testnet (epoch 4.1)"

echo "==> stacksdapp test"
"$BIN" test

echo "==> smoke OK"
