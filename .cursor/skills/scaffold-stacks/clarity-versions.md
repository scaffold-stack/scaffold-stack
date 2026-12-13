# Clarity versions and epochs

Scaffold Stacks supports Clarity 4, 5, 6, and 7. **New projects default to Clarity 7** (epoch 4.1).

Stacks 4.1 (SIP-046) activated on testnet at burn block 45,300 and on mainnet at Bitcoin block 979,500. Since then **a node accepts a new contract only as Clarity 7**. Contracts deployed earlier keep their version and keep running.

## Version ↔ epoch mapping

| clarity_version | epoch | Stacks epoch | Use case |
|-----------------|-------|--------------|----------|
| 7 | `"4.1"` | 4.1 (devnet burn 170+) | Default. The only version testnet and mainnet accept for new contracts |
| 6 | `"4.0"` | 4.0 | Simnet tests of code written for Clarity 6 |
| 5 | `"3.4"` | 3.4 | Simnet tests of legacy contracts |
| 4 | `"3.0"` | 3.0 | Simnet tests of older contracts |

**Critical:** `clarity_version` and `epoch` must match. Never leave `clarity_version = 5` with `epoch = "4.1"`.

## Adding contracts

```bash
# Default C7 + epoch 4.1
stacksdapp add my-contract

# Older versions (simnet tests only; testnet/mainnet refuse them)
stacksdapp add legacy --clarity-version 6   # epoch 4.0
stacksdapp add older --clarity-version 5    # epoch 3.4
```

`add` writes the matching epoch into `Clarinet.toml` and warns when the version cannot be deployed.

## Moving a contract to Clarity 7

`stacksdapp deploy` stops before signing when the target node is in epoch 4.1 and a contract is set below Clarity 7. To migrate:

1. Set `clarity_version = 7` **and** `epoch = "4.1"` on each affected `[contracts.*]` entry
2. `stacksdapp check && stacksdapp test`
3. Fix what Clarity 7's stricter type checker reports (below)
4. Deploy again

`stacksdapp doctor` lists contracts below Clarity 7.

### What Clarity 7 rejects that Clarity 6 accepted

These apply only to contracts deployed in epoch 4.1 or later. No built-ins were added or removed.

- Tuples with different fields no longer unify (`if` branches, `is-eq`, list literals)
- Wrong argument counts fail analysis, including `map-set`, `map-insert`, `map-delete`, `var-set`, `get-block-info?`
- A `let` binding with the same name as a top-level definition (constant, data var, map, function)
- `replace-at?` with an element that is empty at analysis time
- A new `define-trait` with a reserved method name
- `fold`'s result type is the least supertype of the initial value and the callback's return type

Runtime changes for all contracts:

- Contract names inside Clarity values are limited to 40 bytes
- A contract-call **transaction** that targets a `define-read-only` function fails with `NoSuchPublicFunction`. Read read-only functions with `fetchCallReadOnlyFunction` (the generated read-only hooks already do); never send them through the wallet
- `from-consensus-buff?` returns `none` for a tuple without exactly the declared fields

Source: [Epoch 4.1 consensus changes](https://docs.stacks.co/reference/epoch-4-1-consensus-changes)

## Deploy implications

### Testnet / mainnet

- Clarity 7 only for new contracts. Deploy checks the node's epoch (`/v2/pox`) and refuses older versions before anything is signed
- Clarity 7 goes out as an unversioned `SmartContract` payload (`@stacks/transactions` 7.8+). The node rejects a versioned publish in epoch 4.1, even one that names Clarity 7
- No Docker required

### Devnet

- Requires **Clarinet 4.3+** (stacks-node 4.1.0, epoch 4.1 at burn 170 on the default schedule)
- Deploy waits for the contract's epoch burn height before broadcasting
- Devnet `settings/Devnet.toml` includes PoX stacking orders required for Clarinet's snapshot. Do not remove them

Run `stacksdapp doctor` to verify the Clarinet version.

## Templates

| Template | Standard | Notes |
|----------|----------|-------|
| `blank` | — | Empty public/read-only stubs |
| `sip010` | SIP-010 | Fungible token — full guide: [sip-standards.md](sip-standards.md) |
| `sip009` | SIP-009 | NFT — full guide: [sip-standards.md](sip-standards.md) |

Templates inherit `--clarity-version` (default 7). Adds trait **requirements** to `Clarinet.toml` automatically.

## Testing

Contract tests use `initSimnet()` via Vitest — no Docker. Simnet runs each contract at its declared version and epoch, so Clarity 4–6 contracts still test.

```bash
stacksdapp test    # runs contracts/tests/*.test.ts
```

## When to use which version

| Scenario | Recommendation |
|----------|----------------|
| New dApp | C7 (default) |
| Anything you will deploy to testnet or mainnet | C7 |
| Reading or testing an existing C5/C6 contract locally | `--clarity-version 5` or `6` |
| Mainnet production | C7; test on testnet first |

## Codegen

`stacksdapp generate` reads ABIs regardless of Clarity version. After version changes, always regenerate bindings.
