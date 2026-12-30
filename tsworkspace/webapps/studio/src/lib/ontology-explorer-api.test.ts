import { Code, ConnectError } from '@connectrpc/connect';
import { mockAtlas } from './rpc.fixture';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { exploreVocabularies, UnauthenticatedError } from '@/lib/api';
import { clearCredential, setCredential } from '@/lib/credential';

afterEach(() => {
  clearCredential();
  vi.unstubAllGlobals();
});

describe('vocabulary exploration transport', () => {
  it('sends domain text in the authenticated body', async () => {
    const result = { vocabularies: [], comparisons: [], turtle: '', basketJson: '', concepts: ['Dataset'] };
    const calls = mockAtlas({
      getServerInfo: () => ({ features: { exploreVocabularies: true } }),
      exploreVocabularies: () => result,
    });
    setCredential('fixture-reader');
    const query = { description: 'The catalog lists datasets.', selectedTerms: ['dcat:Dataset'] };
    await expect(exploreVocabularies(query)).resolves.toMatchObject(result);
    const call = calls.find((c) => c.method === 'exploreVocabularies');
    expect(call?.input).toEqual(query);
    expect(call?.headers.get('authorization')).toBe('Bearer fixture-reader');
  });

  it('does not send domain text to servers without vocabulary exploration', async () => {
    const calls = mockAtlas({ getServerInfo: () => ({}) });
    await expect(exploreVocabularies({ description: 'catalog' })).rejects.toMatchObject({ status: 501 });
    expect(calls.map((call) => call.method)).toEqual(['getServerInfo']);
  });

  it('cancels a pending RPC when the caller aborts', async () => {
    const abort = new AbortController();
    const fetch = vi.fn(
      (_url: string, init: RequestInit) =>
        new Promise<Response>((_resolve, reject) => {
          init.signal?.addEventListener('abort', () => reject(new DOMException('Request canceled', 'AbortError')));
          abort.abort();
        }),
    );
    vi.stubGlobal('fetch', fetch);
    await expect(exploreVocabularies({}, { signal: abort.signal })).rejects.toMatchObject({ name: 'AbortError' });
    expect(fetch).toHaveBeenCalledOnce();
  });

  it('participates in the Studio credential prompt on refusal', async () => {
    mockAtlas({
      getServerInfo: () => ({ features: { exploreVocabularies: true } }),
      exploreVocabularies: () => {
        throw new ConnectError('unauthenticated', Code.Unauthenticated);
      },
    });
    await expect(exploreVocabularies({})).rejects.toBeInstanceOf(UnauthenticatedError);
  });
});
