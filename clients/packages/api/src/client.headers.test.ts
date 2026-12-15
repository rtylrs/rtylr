import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  createApiClient,
  createOneKitFetch,
  setRequestHeaderProvider,
  type OutgoingRequest,
} from './client';

describe('headers an app adds to its own requests', () => {
  afterEach(() => {
    setRequestHeaderProvider('pos', null);
    vi.restoreAllMocks();
  });

  function capture(): { headers: Headers[] } {
    const sent = { headers: [] as Headers[] };
    vi.spyOn(globalThis, 'fetch').mockImplementation(async (_input, init) => {
      sent.headers.push(new Headers(init?.headers));
      return new Response('{}', { status: 200 });
    });
    return sent;
  }

  it('adds them where the provider says, and only for that app', async () => {
    const seen: OutgoingRequest[] = [];
    setRequestHeaderProvider('pos', (request) => {
      seen.push(request);
      return request.method === 'POST' ? { 'X-Extra': 'yes' } : undefined;
    });
    const sent = capture();

    await createOneKitFetch('pos')('https://api.test.com/pos/orders/v1/orders/7/void?x=1', {
      method: 'post',
    });
    await createOneKitFetch('pos')('https://api.test.com/pos/orders/v1/orders/7');
    await createOneKitFetch('hub')('https://api.test.com/pos/orders/v1/orders/7/void', {
      method: 'POST',
    });

    expect(sent.headers.map((h) => h.get('X-Extra'))).toEqual(['yes', null, null]);
    expect(seen).toEqual([
      { method: 'POST', path: '/pos/orders/v1/orders/7/void' },
      { method: 'GET', path: '/pos/orders/v1/orders/7' },
    ]);
  });

  it('keeps a header the caller already set', async () => {
    setRequestHeaderProvider('pos', () => ({ 'X-Extra': 'provider' }));
    const sent = capture();

    await createOneKitFetch('pos')('https://api.test.com/a', { headers: { 'X-Extra': 'caller' } });

    expect(sent.headers[0].get('X-Extra')).toBe('caller');
  });

  it('adds them to the app’s REST client too', async () => {
    setRequestHeaderProvider('pos', (request) =>
      request.method === 'PUT' && request.path.endsWith('/resume')
        ? { 'X-Extra': 'rest' }
        : undefined
    );
    const client = createApiClient('pos');
    const sent: (string | null)[] = [];
    client.defaults.adapter = async (config) => {
      sent.push(config.headers.get('X-Extra')?.toString() ?? null);
      return { data: {}, status: 200, statusText: 'OK', headers: {}, config };
    };

    await client.put('/pos/orders/7/resume', {});
    await client.get('/pos/orders/7');

    expect(sent).toEqual(['rest', null]);
  });
});
