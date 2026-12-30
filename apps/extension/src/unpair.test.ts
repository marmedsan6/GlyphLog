import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { REVOKE_PENDING_KEY, unpair, type UnpairStorage } from './unpair';

const API = 'https://glyphlog.example';
const fetchMock = vi.fn<typeof fetch>();
let saved: Record<string, unknown>;

const storage: UnpairStorage = {
  get: async (keys) => Object.fromEntries(keys.map((key) => [key, saved[key]])),
  set: async (data) => void Object.assign(saved, data),
  remove: async (keys) => keys.forEach((key) => delete saved[key]),
};

beforeEach(() => {
  saved = { device_token: 'dt_prueba', device_name: 'Extensión Chrome', api_base_url: `${API}/` };
  fetchMock.mockReset();
  vi.stubGlobal('fetch', fetchMock);
});
afterEach(() => vi.unstubAllGlobals());

describe('unpair', () => {
  it('revoca el dispositivo en el servidor y borra el acceso local', async () => {
    fetchMock.mockImplementation(async () => {
      // El acceso local ya no está cuando sale la petición.
      expect(saved.device_token).toBeUndefined();
      return new Response(null, { status: 204 });
    });

    expect(await unpair(storage, API)).toBe(true);

    const [url, options] = fetchMock.mock.calls[0]!;
    expect(url).toBe(`${API}/api/v1/devices/unpair`);
    expect(options).toMatchObject({
      method: 'POST',
      headers: { Authorization: 'Bearer dt_prueba' },
    });
    expect(saved).toEqual({ api_base_url: `${API}/` });
  });

  it('un token que el servidor ya no acepta cuenta como revocado', async () => {
    fetchMock.mockResolvedValue(new Response('{}', { status: 401 }));

    expect(await unpair(storage, API)).toBe(true);
    expect(saved[REVOKE_PENDING_KEY]).toBeUndefined();
  });

  it.each([
    ['no hay conexión', () => Promise.reject(new TypeError('Failed to fetch'))],
    ['el servidor falla', () => Promise.resolve(new Response('', { status: 502 }))],
    ['el servidor es anterior a esta ruta', () => Promise.resolve(new Response('', { status: 405 }))],
  ])('si %s, se desvincula en local y deja el aviso', async (_, reply) => {
    fetchMock.mockImplementation(reply);

    expect(await unpair(storage, API)).toBe(false);
    expect(saved).toEqual({ api_base_url: `${API}/`, [REVOKE_PENDING_KEY]: '1' });
  });
});
