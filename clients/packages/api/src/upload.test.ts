import { describe, expect, it, beforeEach, vi, afterEach } from 'vitest';
import { signAssetUrl, uploadAsset } from './upload';
import { resetSessionInvalidationForTests, setSessionRefresh } from './session';

/**
 * rtylr#952 defect 2. uploadAsset's private getToken called
 * decodeURIComponent without the try/catch its two siblings have (client.ts
 * getToken, cookies.ts), so a cookie containing malformed percent-encoding made
 * every upload throw URIError synchronously, before any request was attempted.
 *
 * document.cookie is assigned rather than redefined: the shared test setup
 * already installs a non-configurable getter/setter pair over it.
 */
const JWT = 'aaa.bbb.ccc';

beforeEach(() => {
  document.cookie = '';
  vi.stubGlobal(
    'fetch',
    vi.fn(async () => ({
      ok: true,
      status: 200,
      json: async () => ({ url: 'https://cdn.example/a.png', key: 'a.png' }),
      text: async () => '',
    }))
  );
});
afterEach(() => {
  resetSessionInvalidationForTests();
  vi.unstubAllGlobals();
});

describe('uploadAsset token parsing', () => {
  it('does not retry a private file under a different business after session refresh', async () => {
    const token = (id: number) => `aaa.${btoa(JSON.stringify({ business_id: id }))}.sig`;
    document.cookie = `token=${token(101)}`;
    const send = vi.fn().mockResolvedValue({ ok: false, status: 401, text: async () => '' });
    vi.stubGlobal('fetch', send);
    setSessionRefresh(async () => {
      document.cookie = `token=${token(202)}`;
      return 'refreshed';
    });
    await expect(
      uploadAsset(new File(['x'], 'receipt.png'), { expectedBusinessId: '101', visibility: 'private' })
    ).rejects.toMatchObject({ statusCode: 401 });
    expect(send).toHaveBeenCalledTimes(1);
  });

  it('does not throw when the cookie has malformed percent-encoding', async () => {
    // '%E0%A4%A' is an incomplete escape, so decodeURIComponent throws URIError.
    document.cookie = `token=${JWT}%E0%A4%A`;
    const file = new File(['x'], 'a.png', { type: 'image/png' });
    await expect(uploadAsset(file)).resolves.toBeTruthy();
  });

  it('still uploads with a well-formed cookie', async () => {
    document.cookie = `token=${JWT}`;
    const file = new File(['x'], 'a.png', { type: 'image/png' });
    await expect(uploadAsset(file)).resolves.toBeTruthy();
  });
});

describe('signAssetUrl', () => {
  it('asks the CDN to sign the file with the user token and returns the link', async () => {
    document.cookie = `token=${JWT}`;
    const fetchMock = vi.fn(async () => ({
      ok: true,
      status: 200,
      json: async () => ({ url: 'https://cdn.example/files/x?sig=s', expires_at: 99 }),
      text: async () => '',
    }));
    vi.stubGlobal('fetch', fetchMock);

    await expect(
      signAssetUrl('https://cdn.example/files/x', { cdnBaseUrl: 'https://cdn.example/' })
    ).resolves.toEqual({ url: 'https://cdn.example/files/x?sig=s', expiresAt: 99 });

    const [endpoint, init] = fetchMock.mock.calls[0] as unknown as [string, RequestInit];
    expect(endpoint).toBe('https://cdn.example/sign');
    expect((init.headers as Record<string, string>).Authorization).toBe(`Bearer ${JWT}`);
    expect(JSON.parse(init.body as string)).toEqual({
      url: 'https://cdn.example/files/x',
      expires_in: 3600,
    });
  });

  it('reports a refused signature as an error', async () => {
    document.cookie = `token=${JWT}`;
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => ({ ok: false, status: 404, text: async () => 'file not found' }))
    );

    await expect(signAssetUrl('https://cdn.example/files/x')).rejects.toThrow('file not found');
  });
});

describe('signAssetUrl options', () => {
  it('sends a fixed expiry and image options when given', async () => {
    document.cookie = `token=${JWT}`;
    const fetchMock = vi.fn(async () => ({
      ok: true,
      status: 200,
      json: async () => ({ url: 'https://cdn.example/images/x?w=160&sig=s', expires_at: 7200 }),
      text: async () => '',
    }));
    vi.stubGlobal('fetch', fetchMock);

    await signAssetUrl('/images/x', { expiresAt: 7200, params: { w: '160' } });

    const [, init] = fetchMock.mock.calls[0] as unknown as [string, RequestInit];
    expect(JSON.parse(init.body as string)).toEqual({
      url: '/images/x',
      expires_at: 7200,
      params: { w: '160' },
    });
  });

  it('refreshes an expired token on 401 and retries upload and sign once', async () => {
    const expiredJwt = 'exp.bbb.ccc';
    const freshJwt = 'new.bbb.ccc';
    document.cookie = `token=${expiredJwt}`;
    setSessionRefresh(async () => {
      document.cookie = `token=${freshJwt}`;
      return 'refreshed';
    });

    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce({ ok: false, status: 401, text: async () => 'unauthorized' })
      .mockResolvedValueOnce({
        ok: true,
        status: 200,
        json: async () => ({ url: 'https://cdn.example/files/x?sig=s', expires_at: 7200 }),
        text: async () => '',
      })
      .mockResolvedValueOnce({ ok: false, status: 401, text: async () => 'unauthorized' })
      .mockResolvedValueOnce({
        ok: true,
        status: 201,
        json: async () => ({ id: 'x', url: 'https://cdn.example/files/x', mime: 'image/png', size: 1 }),
        text: async () => '',
      });
    vi.stubGlobal('fetch', fetchMock);

    const signed = await signAssetUrl('/files/x');
    expect(signed.url).toBe('https://cdn.example/files/x?sig=s');
    expect((fetchMock.mock.calls[0]?.[1] as RequestInit).headers).toMatchObject({
      Authorization: `Bearer ${expiredJwt}`,
    });
    expect((fetchMock.mock.calls[1]?.[1] as RequestInit).headers).toMatchObject({
      Authorization: `Bearer ${freshJwt}`,
    });

    document.cookie = `token=${expiredJwt}`;
    const uploaded = await uploadAsset(new File(['x'], 'a.png', { type: 'image/png' }));
    expect(uploaded.url).toBe('https://cdn.example/files/x');
    expect((fetchMock.mock.calls[3]?.[1] as RequestInit).headers).toMatchObject({
      Authorization: `Bearer ${freshJwt}`,
    });
  });
});

describe('uploadAsset refusals', () => {
  it('keeps the HTTP status of a refused upload, with the message the CDN sent', async () => {
    document.cookie = `token=${JWT}`;
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => ({ ok: false, status: 413, json: async () => ({}), text: async () => 'File too large' }))
    );
    const file = new File(['x'], 'a.png', { type: 'image/png' });

    await expect(uploadAsset(file)).rejects.toMatchObject({ statusCode: 413, message: 'File too large' });
  });

  it('reports an upload with nobody signed in as a 401', async () => {
    const file = new File(['x'], 'a.png', { type: 'image/png' });

    await expect(uploadAsset(file)).rejects.toMatchObject({
      statusCode: 401,
      message: 'You need to sign in before uploading files.',
    });
  });
});
