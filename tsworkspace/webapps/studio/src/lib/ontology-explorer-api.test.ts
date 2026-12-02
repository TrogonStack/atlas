import { afterEach, describe, expect, it, vi } from 'vitest';
import { exploreVocabularies, UnauthenticatedError } from '@/lib/api';
import { clearCredential, setCredential } from '@/lib/credential';

afterEach(() => {
  clearCredential();
  vi.unstubAllGlobals();
});

describe('vocabulary exploration transport', () => {
  it('sends domain text in the authenticated body and forwards cancellation', async () => {
    const result = { vocabularies: [], comparisons: [], turtle: '', basketJson: '', concepts: ['Dataset'] };
    const fetch = vi.fn<typeof globalThis.fetch>().mockResolvedValue(Response.json(result));
    vi.stubGlobal('fetch', fetch);
    setCredential('fixture-reader');
    const abort = new AbortController();
    const query = { description: 'The catalog lists datasets.', selectedTerms: ['dcat:Dataset'] };
    await expect(exploreVocabularies(query, { signal: abort.signal })).resolves.toEqual(result);
    const [url, init] = fetch.mock.calls[0];
    expect(url).toBe('/api/vocabularies/explore');
    expect(init).toMatchObject({ method: 'POST', headers: { Authorization: 'Bearer fixture-reader' } });
    expect(JSON.parse(String(init?.body))).toEqual(query);
    abort.abort();
    expect(init?.signal?.aborted).toBe(true);
  });

  it('participates in the Studio credential prompt on refusal', async () => {
    vi.stubGlobal('fetch', vi.fn().mockResolvedValue(Response.json({ error: 'unauthenticated' }, { status: 401 })));
    await expect(exploreVocabularies({})).rejects.toBeInstanceOf(UnauthenticatedError);
  });
});
