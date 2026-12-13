"use client";

import { HDKey } from '@scure/bip32';
import { mnemonicToSeedSync } from '@scure/bip39';
import { bytesToHex } from '@stacks/common';
import {
  ClarityType,
  ClarityValue,
  PostConditionMode,
  broadcastTransaction,
  cvToString,
  hexToCV,
  makeContractCall,
  privateKeyToAddress,
} from '@stacks/transactions';
import { getDevnetCoreNetwork, scaffoldConfig, devnetCoreBaseUrl } from '../scaffold.config';

/** 0.1 STX: well above the 1 microSTX/byte relay minimum for any contract call. */
const DEVNET_CONTRACT_CALL_FEE = 100_000n;
const DERIVATION_PATH = "m/44'/5757'/0'/0/0";
const STORAGE_KEY = 'stacksdapp.devnet.burner';

type BurnerSeed = {
  id: string;
  label: string;
  mnemonic: string;
};

export type DevnetBurner = {
  id: string;
  label: string;
  address: string;
  privateKey: string;
};

const BURNER_SEEDS: BurnerSeed[] = [
  {
    id: 'deployer',
    label: 'deployer',
    mnemonic: 'twice kind fence tip hidden tilt action fragile skin nothing glory cousin green tomorrow spring wrist shed math olympic multiply hip blue scout claw',
  },
  {
    id: 'wallet_1',
    label: 'wallet_1',
    mnemonic: 'sell invite acquire kitten bamboo drastic jelly vivid peace spawn twice guilt pave pen trash pretty park cube fragile unaware remain midnight betray rebuild',
  },
  {
    id: 'wallet_2',
    label: 'wallet_2',
    mnemonic: 'hold excess usual excess ring elephant install account glad dry fragile donkey gaze humble truck breeze nation gasp vacuum limb head keep delay hospital',
  },
  {
    id: 'wallet_3',
    label: 'wallet_3',
    mnemonic: 'cycle puppy glare enroll cost improve round trend wrist mushroom scorpion tower claim oppose clever elephant dinosaur eight problem before frozen dune wagon high',
  },
];

let cachedBurners: DevnetBurner[] | null = null;

function deriveBurner(seed: BurnerSeed): DevnetBurner {
  const root = HDKey.fromMasterSeed(mnemonicToSeedSync(seed.mnemonic));
  const child = root.derive(DERIVATION_PATH);
  if (!child.privateKey) {
    throw new Error(`Failed to derive private key for ${seed.id}`);
  }
  const privateKey = `${bytesToHex(child.privateKey)}01`;
  return {
    id: seed.id,
    label: seed.label,
    address: privateKeyToAddress(privateKey, 'testnet'),
    privateKey,
  };
}

export function getDevnetBurners(): DevnetBurner[] {
  if (!cachedBurners) {
    cachedBurners = BURNER_SEEDS.map(deriveBurner);
  }
  return cachedBurners;
}

export function getSelectedBurner(): DevnetBurner | null {
  if (typeof window === 'undefined') return null;
  const burnerId = window.localStorage.getItem(STORAGE_KEY);
  if (!burnerId) return null;
  return getDevnetBurners().find(burner => burner.id === burnerId) ?? null;
}

export function setSelectedBurner(burnerId: string): DevnetBurner {
  const burner = getDevnetBurners().find(item => item.id === burnerId);
  if (!burner) {
    throw new Error(`Unknown devnet wallet: ${burnerId}`);
  }
  if (typeof window !== 'undefined') {
    window.localStorage.setItem(STORAGE_KEY, burner.id);
  }
  return burner;
}

export function clearSelectedBurner() {
  if (typeof window !== 'undefined') {
    window.localStorage.removeItem(STORAGE_KEY);
  }
}

export function getDevnetSenderAddress(): string | null {
  if (!scaffoldConfig.isDevnet) return null;
  return getSelectedBurner()?.address ?? null;
}

export function parseMicrostacks(raw: unknown): bigint | null {
  if (typeof raw === 'bigint') return raw;
  if (typeof raw === 'number' && Number.isFinite(raw)) return BigInt(Math.trunc(raw));
  if (typeof raw !== 'string' || raw.length === 0) return null;
  try {
    if (raw.startsWith('0x') || raw.startsWith('0X')) return BigInt(raw);
    if (/^\d+$/.test(raw)) return BigInt(raw);
  } catch {
    return null;
  }
  return null;
}

export function formatStx(micro: bigint): string {
  const whole = micro / 1_000_000n;
  const frac = micro % 1_000_000n;
  if (frac === 0n) return `${whole.toString()} STX`;
  const fracText = frac.toString().padStart(6, '0').replace(/0+$/, '');
  return `${whole.toString()}.${fracText} STX`;
}

/** Devnet RPC calls give up after this long, so one stalled request cannot freeze a status poll. */
const DEVNET_RPC_TIMEOUT_MS = 15_000;

function devnetRpc(path: string, init: RequestInit = {}): Promise<Response> {
  return fetch(`${devnetCoreBaseUrl()}${path}`, {
    cache: 'no-store',
    ...init,
    signal: AbortSignal.timeout(DEVNET_RPC_TIMEOUT_MS),
  });
}

export async function fetchDevnetBalance(address: string): Promise<string | null> {
  try {
    const response = await devnetRpc(`/v2/accounts/${address}?proof=0`);
    if (!response.ok) return null;
    const body = await response.json();
    const micro = parseMicrostacks(body?.balance);
    return micro == null ? null : formatStx(micro);
  } catch {
    return null;
  }
}

export type DevnetTxPoll =
  | { state: 'pending' }
  | { state: 'success' }
  | { state: 'abort'; message: string }
  | { state: 'error'; message: string };

/** Nonce each broadcast used, so a poll can tell when the tx is mined without an index. */
const inflightNonces = new Map<string, { sender: string; nonce: bigint }>();

export function trackDevnetTx(txid: string, sender: string, nonce: bigint) {
  inflightNonces.set(normalizeTxid(txid), { sender, nonce });
}

/** The sender's account nonce moves past the tx nonce once a block includes the tx. */
export function devnetTxIncluded(accountNonce: bigint, txNonce: bigint): boolean {
  return accountNonce > txNonce;
}

function normalizeTxid(txid: string): string {
  return txid.toLowerCase().replace(/^0x/, '');
}

/**
 * Clarinet's devnet always runs stacks-node with `[connection_options] auth_token = "12345"`.
 * The block replay endpoint (`/v3/blocks/replay/:block_id`) requires that token.
 */
const DEVNET_NODE_AUTH_TOKEN = '12345';
/** How far back from the tip to look for a mined tx before falling back to inclusion. */
const REPLAY_WALK_LIMIT = 30;
/** Polls to retry a mined tx that the replay walk has not found yet. */
const REPLAY_MISS_LIMIT = 3;

export type ReplayedDevnetTx = {
  txid: string;
  result_hex?: string;
  post_condition_aborted?: boolean;
  vm_error?: string | null;
};

type ReplayedDevnetBlock = { parentBlockId: string | null; txs: ReplayedDevnetTx[] };

/** Blocks never change once mined, so a replay is cached by block id. */
const replayCache = new Map<string, ReplayedDevnetBlock>();
const REPLAY_CACHE_LIMIT = 128;
const replayMisses = new Map<string, number>();

/** Map a replayed tx receipt onto the hook's status, the same way the Hiro API reports it. */
export function devnetOutcomeFromReplay(tx: ReplayedDevnetTx): DevnetTxPoll {
  if (tx.post_condition_aborted) {
    return { state: 'abort', message: 'Transaction aborted by a post-condition.' };
  }
  if (tx.result_hex) {
    try {
      const result = hexToCV(tx.result_hex);
      if (result.type === ClarityType.ResponseErr) {
        return { state: 'abort', message: cvToString(result) };
      }
    } catch {
      // Unreadable result: fall through to the VM error, if any.
    }
  }
  if (tx.vm_error) {
    return { state: 'abort', message: tx.vm_error };
  }
  return { state: 'success' };
}

async function replayBlock(blockId: string): Promise<ReplayedDevnetBlock | null> {
  const cached = replayCache.get(blockId);
  if (cached) return cached;
  try {
    const response = await devnetRpc(`/v3/blocks/replay/${blockId}`, {
      headers: { authorization: DEVNET_NODE_AUTH_TOKEN },
    });
    if (!response.ok) return null;
    const body = await response.json();
    const block: ReplayedDevnetBlock = {
      parentBlockId: typeof body?.parent_block_id === 'string' ? body.parent_block_id : null,
      txs: Array.isArray(body?.transactions) ? body.transactions : [],
    };
    if (replayCache.size >= REPLAY_CACHE_LIMIT) {
      const oldest = replayCache.keys().next().value;
      if (oldest !== undefined) replayCache.delete(oldest);
    }
    replayCache.set(blockId, block);
    return block;
  } catch {
    return null;
  }
}

async function fetchTipBlockId(): Promise<string | null> {
  try {
    const response = await devnetRpc('/v3/tenures/info');
    if (!response.ok) return null;
    const body = await response.json();
    return typeof body?.tip_block_id === 'string' ? body.tip_block_id : null;
  } catch {
    return null;
  }
}

/**
 * Find a mined tx's receipt by replaying blocks back from the tip.
 * Returns `undefined` when the node cannot replay (endpoint off or wrong token).
 */
async function findReplayedTx(txid: string): Promise<ReplayedDevnetTx | null | undefined> {
  let blockId = await fetchTipBlockId();
  if (!blockId) return undefined;
  for (let depth = 0; depth < REPLAY_WALK_LIMIT && blockId; depth += 1) {
    const block = await replayBlock(blockId);
    if (!block) return depth === 0 ? undefined : null;
    const tx = block.txs.find(candidate => normalizeTxid(String(candidate.txid ?? '')) === txid);
    if (tx) return tx;
    blockId = block.parentBlockId;
  }
  return null;
}

async function fetchAccountNonce(address: string): Promise<bigint | null> {
  try {
    const response = await devnetRpc(`/v2/accounts/${address}?proof=0`);
    if (!response.ok) return null;
    const body = await response.json();
    if (typeof body?.nonce === 'number' || typeof body?.nonce === 'string') {
      return BigInt(body.nonce);
    }
  } catch {
    return null;
  }
  return null;
}

/** Next nonce for a devnet sender: the account nonce, past any tx this page sent that is not mined yet. */
export function nextNonceAfterPending(accountNonce: bigint, pendingNonces: bigint[]): bigint {
  return pendingNonces.reduce(
    (next, pending) => (pending >= next ? pending + 1n : next),
    accountNonce,
  );
}

async function nextDevnetNonce(address: string): Promise<bigint | null> {
  const accountNonce = await fetchAccountNonce(address);
  if (accountNonce == null) return null;
  const pending = [...inflightNonces.values()]
    .filter(entry => entry.sender === address)
    .map(entry => entry.nonce)
    .sort((a, b) => (a < b ? -1 : a > b ? 1 : 0));
  return nextNonceAfterPending(accountNonce, pending);
}

/**
 * Devnet tx status without stacks-api or a tx index: wait until the sender nonce shows the tx
 * is mined, then replay recent blocks to read its result, so `(err ...)` shows as an abort.
 */
export async function readDevnetTxStatus(rawTxid: string): Promise<DevnetTxPoll> {
  const txid = normalizeTxid(rawTxid);
  const tracked = inflightNonces.get(txid);
  if (tracked) {
    const accountNonce = await fetchAccountNonce(tracked.sender);
    if (accountNonce == null || !devnetTxIncluded(accountNonce, tracked.nonce)) {
      return { state: 'pending' };
    }
  }

  const replayed = await findReplayedTx(txid);
  if (replayed) {
    inflightNonces.delete(txid);
    replayMisses.delete(txid);
    return devnetOutcomeFromReplay(replayed);
  }
  if (!tracked) return { state: 'pending' };

  // Mined, but no receipt to read: the node cannot replay, or the walk has not reached it yet.
  const misses = (replayMisses.get(txid) ?? 0) + 1;
  if (replayed === null && misses < REPLAY_MISS_LIMIT) {
    replayMisses.set(txid, misses);
    return { state: 'pending' };
  }
  inflightNonces.delete(txid);
  replayMisses.delete(txid);
  return { state: 'success' };
}

export async function callDevnetContract({
  contract,
  functionName,
  functionArgs = [],
  postConditions = [],
}: {
  contract: string;
  functionName: string;
  functionArgs?: ClarityValue[];
  postConditions?: any[];
}): Promise<any> {
  if (!scaffoldConfig.isDevnet) {
    throw new Error('Devnet signer requested outside devnet mode');
  }

  const burner = getSelectedBurner();
  if (!burner) {
    throw new Error('Choose a devnet wallet first.');
  }
  const dot = contract.lastIndexOf('.');
  if (dot < 0) {
    throw new Error(`Invalid contract identifier: ${contract}`);
  }

  const network = getDevnetCoreNetwork();
  // Set the nonce here: left to the library, it first asks a Hiro API route devnet does not run.
  const nonce = await nextDevnetNonce(burner.address);
  const transaction = await makeContractCall({
    contractAddress: contract.slice(0, dot),
    contractName: contract.slice(dot + 1),
    functionName,
    functionArgs,
    postConditions,
    // Match hosted networks: Deny only when the caller passed post-conditions.
    postConditionMode: postConditions.length > 0 ? PostConditionMode.Deny : PostConditionMode.Allow,
    senderKey: burner.privateKey,
    network,
    validateWithAbi: false,
    // Devnet STX is free. A fixed fee skips the node's fee estimator, which can be
    // unavailable on a young chain or slow under load and would fail the call.
    fee: DEVNET_CONTRACT_CALL_FEE,
    ...(nonce != null ? { nonce } : {}),
  });

  const result: any = await broadcastTransaction({ transaction, network });
  if (!result?.txid || result?.error || result?.reason) {
    const detail = result?.reason || result?.error || 'Devnet transaction failed';
    throw new Error(typeof detail === 'string' ? detail : JSON.stringify(detail));
  }
  const spentNonce = (transaction as { auth?: { spendingCondition?: { nonce?: bigint | number } } })
    .auth?.spendingCondition?.nonce;
  if (spentNonce != null) {
    trackDevnetTx(result.txid, burner.address, BigInt(spentNonce));
  }
  return result;
}
