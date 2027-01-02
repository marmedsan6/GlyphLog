// Centraliza el acceso a variables de entorno con validación temprana.
//
// REGLA DE SEGURIDAD:
// Solo añadir variables con prefijo VITE_ en este archivo.
// Las variables VITE_ son públicas — visibles en el bundle de producción.
// Secretos, API keys privadas y credenciales van EXCLUSIVAMENTE en el backend.

function requireEnvVar(key: string): string {
  const value = import.meta.env[key] as string | undefined
  if (!value) {
    throw new Error(
      `[GlyphLog] Variable de entorno "${key}" no está definida.\n` +
        `Copia .env.example a .env.local y configura el valor correcto.`
    )
  }
  return value
}

// Las variables opcionales devuelven string vacío cuando faltan — el llamador
// decide cómo degradar (ej: ocultar el botón de Google si no hay client_id).
function optionalEnvVar(key: string): string {
  return (import.meta.env[key] as string | undefined) ?? ''
}

export const env = {
  apiUrl: requireEnvVar('VITE_API_URL'),
  // En producción con mismo origen, VITE_API_BASE_URL puede estar vacío.
  // requireEnvVar rechaza strings vacíos (son falsy), así que usamos
  // una lectura directa con fallback a string vacío.
  apiBaseUrl: (import.meta.env['VITE_API_BASE_URL'] as string) ?? '',
  // VITE_GOOGLE_CLIENT_ID es OPCIONAL: si está vacío, el botón de Google
  // no se renderiza y el endpoint backend responde 503 (modo degradado).
  // Sigue el mismo Client ID que GOOGLE_CLIENT_ID en el backend.
  googleClientId: optionalEnvVar('VITE_GOOGLE_CLIENT_ID'),
  turnstileSiteKey: optionalEnvVar('VITE_TURNSTILE_SITE_KEY'),
  companionExtensionId: optionalEnvVar('VITE_COMPANION_EXTENSION_ID'),
  companionStoreUrl: optionalEnvVar('VITE_COMPANION_STORE_URL'),
  supportKofiUrl: optionalEnvVar('VITE_SUPPORT_KOFI_URL').trim(),
  supportGithubUrl: optionalEnvVar('VITE_SUPPORT_GITHUB_URL').trim(),
  // Instante en que se compiló la web. La pone vite.config.ts.
  appVersion: __APP_VERSION__,
  // Las funciones de IA de la web (chat, widget, importación y recomendaciones)
  // necesitan un modelo en el servidor (Bedrock). Con
  // VITE_ENABLE_GLYPHAI=false se ocultan y sus rutas explican cómo usar GlyphAI
  // con la suscripción propia del usuario vía MCP. Activado por defecto.
  glyphaiEnabled: optionalEnvVar('VITE_ENABLE_GLYPHAI') !== 'false',
} as const
