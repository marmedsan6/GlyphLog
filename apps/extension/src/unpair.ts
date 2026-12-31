/**
 * Desvincular la extensión: borra el acceso local y revoca el dispositivo en GlyphLog.
 *
 * Corre en el service worker porque el popup se cierra al perder el foco y cortaría la
 * petición a medias.
 */

const REVOKE_TIMEOUT_MS = 8000;

/** Queda guardado mientras no conste que el servidor ha revocado el dispositivo. */
export const REVOKE_PENDING_KEY = 'revoke_pending';

export interface UnpairStorage {
  get(keys: string[]): Promise<Record<string, unknown>>;
  set(data: Record<string, unknown>): Promise<void>;
  remove(keys: string[]): Promise<void>;
}

/** Devuelve si el dispositivo ha quedado revocado en el servidor. En local, siempre. */
export async function unpair(storage: UnpairStorage, defaultApiUrl: string): Promise<boolean> {
  const { device_token: token, api_base_url: apiUrl } = await storage.get([
    'device_token',
    'api_base_url',
  ]);
  // Antes de llamar al servidor: aunque algo se corte, no queda acceso local y sí el aviso.
  await storage.set({ [REVOKE_PENDING_KEY]: '1' });
  await storage.remove(['device_token', 'device_name']);

  const revoked = !token || (await revoke(String(token), String(apiUrl || defaultApiUrl)));
  if (revoked) {
    await storage.remove([REVOKE_PENDING_KEY]);
  }
  return revoked;
}

async function revoke(token: string, apiUrl: string): Promise<boolean> {
  try {
    const response = await fetch(`${apiUrl.replace(/\/+$/, '')}/api/v1/devices/unpair`, {
      method: 'POST',
      headers: { Authorization: `Bearer ${token}` },
      signal: AbortSignal.timeout(REVOKE_TIMEOUT_MS),
    });
    // 401: el token ya no valía, porque se revocó desde la web o caducó.
    return response.ok || response.status === 401;
  } catch {
    return false;
  }
}
