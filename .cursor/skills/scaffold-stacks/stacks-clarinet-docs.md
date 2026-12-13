# Clarinet — official docs map (beyond stacksdapp CLI)

Scaffold wraps Clarinet via **`stacksdapp check`**, **`test`**, **`deploy`**, and **`dev`**. This file maps **Hiro Clarinet documentation** for when agents need Clarinet features not covered in [cli-reference.md](cli-reference.md).

**Index:** [stacks-docs-index.md](stacks-docs-index.md) · [Clarinet overview](https://docs.stacks.co/clarinet/overview.md)

## stacksdapp vs raw Clarinet

| Goal | Prefer | Clarinet doc (if needed) |
|------|--------|--------------------------|
| Type-check | `stacksdapp check` | [Validation and Analysis](https://docs.stacks.co/clarinet/validation-and-analysis.md) |
| Unit tests | `stacksdapp test` | [Unit Testing](https://docs.stacks.co/clarinet/testing-with-clarinet-sdk.md) |
| Local chain | `stacksdapp dev` | [Local Blockchain Development](https://docs.stacks.co/clarinet/local-blockchain-development.md) |
| Deploy testnet/mainnet | `stacksdapp deploy --yes` | [Contract Deployment](https://docs.stacks.co/clarinet/contract-deployment.md) |
| New project layout | `stacksdapp new` | [Project Structure](https://docs.stacks.co/clarinet/project-structure.md) |

**Agent rule:** Do not tell users to run raw `clarinet devnet start` alongside `stacksdapp dev` — port conflicts. See [troubleshooting.md](troubleshooting.md).

## Version requirements (scaffold defaults)

| Tool | Version | Why |
|------|---------|-----|
| **Clarinet** | **4.3+** | Epoch 4.1 / Clarity 7; devnet runs stacks-node 4.1.0 (epoch 4.1 at burn 170) |
| `@stacks/clarinet-sdk` | **4.3.0** | Matches Clarinet in `contracts/package.json` and `frontend/package.json` |
| `@stacks/transactions` | **7.8.0+** | Sends Clarity 7 as an unversioned publish |
| Default contract | Clarity **7**, epoch **4.1** | See [clarity-versions.md](clarity-versions.md) |

`stacksdapp doctor` fails if Clarinet is below 4.3, and `check`, `deploy`, and `dev` refuse to run.

## Testing (Vitest + simnet)

| Topic | Doc |
|-------|-----|
| Testing guide | [Unit Testing](https://docs.stacks.co/clarinet/testing-with-clarinet-sdk.md) |
| SDK reference | [SDK Reference](https://docs.stacks.co/reference/clarinet-js-sdk/sdk-reference.md) |
| Simnet-only code | [Simnet-only code](https://docs.stacks.co/clarinet/simnet-only-code.md) |
| Mainnet simulation | [Mainnet Execution Simulation](https://docs.stacks.co/clarinet/mainnet-execution-simulation.md) |

Scaffold test layout:

```
contracts/tests/*.test.ts    # Vitest + simnet (generated for add --template)
contracts/vitest.config.ts   # clarinet environment
```

Example pattern (from generated SIP templates):

```typescript
import { Cl } from '@stacks/transactions';

const accounts = simnet.getAccounts();
const deployer = accounts.get('deployer')!;

const { result } = simnet.callPublicFn(
  'my-token',
  'mint',
  [Cl.uint(100), Cl.standardPrincipal(deployer)],
  deployer,
);
```

## Validation & analysis

| Topic | Doc |
|-------|-----|
| Linter | [Validation and Analysis](https://docs.stacks.co/clarinet/validation-and-analysis.md) |
| Formatter | [Clarity Formatter](https://docs.stacks.co/clarinet/clarity-formatter.md) |
| Contract interaction | [Contract Interaction](https://docs.stacks.co/clarinet/contract-interaction.md) |

New projects use Clarinet's default lints. Clarinet 4 removed check_checker and ignores `[repl.analysis]`; configure lints under `[linter.lints]` and `[linter.groups]`.

## Deployment

| Topic | Doc |
|-------|-----|
| Deployment guide | [Contract Deployment](https://docs.stacks.co/clarinet/contract-deployment.md) |
| Clarinet CLI deploy commands | [CLI Reference](https://docs.stacks.co/reference/clarinet/cli-reference.md) |

Scaffold **`stacksdapp deploy`** generates plans, handles testnet broadcast, devnet epoch gating, and auto-versioning — prefer it over manual `clarinet deployments apply` in scaffold projects.

## Devnet & integrations

| Topic | Doc |
|-------|-----|
| Local devnet | [Local Blockchain Development](https://docs.stacks.co/clarinet/local-blockchain-development.md) |
| Stacks.js integration | [Stacks.js Integration](https://docs.stacks.co/clarinet/integrations/stacks.js.md) |
| sBTC integration | [sBTC Integration](https://docs.stacks.co/clarinet/integrations/sbtc.md) |
| VSCode extension | [Clarity VSCode Extension](https://docs.stacks.co/clarinet/integrations/clarity-vscode-extension.md) |
| FAQ | [Clarinet FAQ](https://docs.stacks.co/clarinet/faq.md) |

## Rendezvous (fuzz testing)

Optional advanced testing — not run by default in scaffold.

| Topic | Doc |
|-------|-----|
| Overview | [Rendezvous Overview](https://docs.stacks.co/rendezvous/overview.md) |
| Quickstart | [Rendezvous Quickstart](https://docs.stacks.co/rendezvous/quickstart.md) |
| CLI reference | [Rendezvous Reference](https://docs.stacks.co/reference/rendezvous/reference.md) |

Add to mature projects after `stacksdapp test` passes.

## Clarity language reference (official)

| Topic | Doc |
|-------|-----|
| All functions | [Functions](https://docs.stacks.co/reference/clarity/functions.md) |
| Types | [Types](https://docs.stacks.co/reference/clarity/types.md) |
| Keywords | [Keywords](https://docs.stacks.co/reference/clarity/keywords.md) |

Shorter cheat sheet: [clarity-language.md](clarity-language.md)

## Agent rules

- Clarinet **4.3+** for Clarity 7 — see [troubleshooting.md](troubleshooting.md) if devnet stalls
- New contracts on testnet/mainnet must be Clarity 7 (epoch **4.1**) — [clarity-versions.md](clarity-versions.md)
- For doc gaps, fetch [llms.txt](https://docs.stacks.co/llms.txt) → Clarinet section
