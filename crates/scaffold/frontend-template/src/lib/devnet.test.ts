import { afterEach, describe, expect, it, vi } from 'vitest';
import { cvToHex, noneCV, responseErrorCV, responseOkCV, trueCV, uintCV } from '@stacks/transactions';
import {
  devnetOutcomeFromReplay,
  devnetTxIncluded,
  formatStx,
  getDevnetBurners,
  nextNonceAfterPending,
  parseMicrostacks,
  readDevnetTxStatus,
  trackDevnetTx,
} from './devnet';

describe('devnet wallets', () => {
  it('derives the public Clarinet deployer and three funded wallets', () => {
    const burners = getDevnetBurners();
    expect(burners.map(burner => burner.id)).toEqual([
      'deployer',
      'wallet_1',
      'wallet_2',
      'wallet_3',
    ]);
    expect(burners[0]?.address).toBe('ST1PQHQKV0RJXZFY1DGX8MNSNYVE3VGZJSRTPGZGM');
    expect(burners[1]?.address).toBe('ST1SJ3DTE5DN7X54YDH5D64R3BCB6A2AG2ZQ8YPD5');
  });

  it('treats a tx as mined once the account nonce moves past it', () => {
    expect(devnetTxIncluded(3n, 2n)).toBe(true);
    expect(devnetTxIncluded(2n, 2n)).toBe(false);
  });

  it('picks the next nonce past unmined txs from this page', () => {
    expect(nextNonceAfterPending(5n, [])).toBe(5n);
    expect(nextNonceAfterPending(5n, [5n, 6n])).toBe(7n);
    // Already-mined entries below the account nonce are ignored.
    expect(nextNonceAfterPending(5n, [3n, 4n])).toBe(5n);
  });

  it('reads success and aborts from a replayed block receipt', () => {
    const txid = 'ab'.repeat(32);
    expect(devnetOutcomeFromReplay({ txid, result_hex: cvToHex(responseOkCV(trueCV())) })).toEqual({
      state: 'success',
    });
    expect(devnetOutcomeFromReplay({ txid, result_hex: cvToHex(responseErrorCV(uintCV(1))) })).toEqual({
      state: 'abort',
      message: '(err u1)',
    });
    // A runtime error is recorded as (err none) with the VM error alongside.
    expect(
      devnetOutcomeFromReplay({
        txid,
        result_hex: cvToHex(responseErrorCV(noneCV())),
        vm_error: 'DivisionByZero',
      }),
    ).toEqual({ state: 'abort', message: '(err none)' });
    expect(
      devnetOutcomeFromReplay({
        txid,
        result_hex: cvToHex(responseOkCV(trueCV())),
        post_condition_aborted: true,
      }),
    ).toEqual({ state: 'abort', message: 'Transaction aborted by a post-condition.' });
  });

  it('formats core-node balances', () => {
    expect(parseMicrostacks('0x5af3107a4000')).toBe(100_000_000_000_000n);
    expect(formatStx(100_000_000_000_000n)).toBe('100000000 STX');
    expect(formatStx(1_500_000n)).toBe('1.5 STX');
  });
});

describe('devnet tx status lookup', () => {
  const sender = 'ST1PQHQKV0RJXZFY1DGX8MNSNYVE3VGZJSRTPGZGM';

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  function stubNode(routes: Record<string, () => { status: number; body?: unknown }>) {
    const calls: string[] = [];
    vi.stubGlobal(
      'fetch',
      vi.fn(async (url: string, init?: RequestInit) => {
        const path = new URL(url).pathname;
        calls.push(path);
        const route = routes[path];
        if (!route) return new Response('not found', { status: 404 });
        if (path.startsWith('/v3/blocks/replay/')) {
          const auth = (init?.headers as Record<string, string> | undefined)?.authorization;
          if (auth !== '12345') return new Response('Unauthorized', { status: 401 });
        }
        const { status, body } = route();
        return new Response(JSON.stringify(body ?? {}), { status });
      }),
    );
    return calls;
  }

  it('stays pending until the sender nonce passes the tx', async () => {
    const txid = '11'.repeat(32);
    trackDevnetTx(`0x${txid}`, sender, 7n);
    stubNode({ [`/v2/accounts/${sender}`]: () => ({ status: 200, body: { nonce: 7 } }) });
    expect(await readDevnetTxStatus(txid)).toEqual({ state: 'pending' });
  });

  it('walks back from the tip and reports an (err ...) result as an abort', async () => {
    const txid = '22'.repeat(32);
    const tip = 'aa'.repeat(32);
    const parent = 'bb'.repeat(32);
    trackDevnetTx(`0x${txid}`, sender, 3n);
    const calls = stubNode({
      [`/v2/accounts/${sender}`]: () => ({ status: 200, body: { nonce: 4 } }),
      '/v3/tenures/info': () => ({ status: 200, body: { tip_block_id: tip } }),
      [`/v3/blocks/replay/${tip}`]: () => ({
        status: 200,
        body: { parent_block_id: parent, transactions: [] },
      }),
      [`/v3/blocks/replay/${parent}`]: () => ({
        status: 200,
        body: {
          parent_block_id: 'cc'.repeat(32),
          transactions: [
            { txid, result_hex: cvToHex(responseErrorCV(uintCV(1))), post_condition_aborted: false },
          ],
        },
      }),
    });
    expect(await readDevnetTxStatus(`0x${txid}`)).toEqual({ state: 'abort', message: '(err u1)' });
    expect(calls).toContain(`/v3/blocks/replay/${parent}`);
  });

  it('falls back to inclusion when the node cannot replay blocks', async () => {
    const txid = '33'.repeat(32);
    trackDevnetTx(txid, sender, 0n);
    stubNode({
      [`/v2/accounts/${sender}`]: () => ({ status: 200, body: { nonce: 1 } }),
      '/v3/tenures/info': () => ({ status: 200, body: { tip_block_id: 'dd'.repeat(32) } }),
      // No replay route: the endpoint answers 404, as on a node without it.
    });
    expect(await readDevnetTxStatus(txid)).toEqual({ state: 'success' });
  });
});

