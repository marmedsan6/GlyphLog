import { useState } from 'react'
import { Bot, Check, Copy } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { getAccessToken } from '@/lib/auth-token'

const TOKEN_PLACEHOLDER = '<tu_token>'

/** Configuración MCP remota (formato `.mcp.json`) para el origen indicado. */
export function buildMcpConfig(origin: string, token: string): string {
  const config = {
    mcpServers: {
      glyphlog: {
        type: 'http',
        url: `${origin}/mcp`,
        headers: { Authorization: `Bearer ${token}` },
      },
    },
  }
  return JSON.stringify(config, null, 2)
}

type CopyState = 'idle' | 'copied' | 'error'

/**
 * Sustituye a /chat cuando el servidor no tiene modelo (VITE_ENABLE_GLYPHAI=false).
 * GlyphAI se usa desde el chat del propio usuario (Claude, Codex, Cursor…) a
 * través del servidor MCP, así que el coste del modelo va con su suscripción.
 *
 * El token no se pinta en pantalla: solo se inserta al copiar la configuración.
 */
export function GlyphAIConnectPage() {
  const [copyState, setCopyState] = useState<CopyState>('idle')
  const origin = window.location.origin
  const mcpUrl = `${origin}/mcp`

  async function handleCopy(): Promise<void> {
    const token = getAccessToken() ?? TOKEN_PLACEHOLDER
    try {
      await navigator.clipboard.writeText(buildMcpConfig(origin, token))
      setCopyState('copied')
    } catch {
      setCopyState('error')
    }
  }

  return (
    <div className="mx-auto flex max-w-2xl flex-col gap-6 py-6">
      <div className="flex items-start gap-4">
        <div className="flex h-12 w-12 shrink-0 items-center justify-center rounded-full bg-primary/10">
          <Bot className="h-6 w-6 text-primary" />
        </div>
        <div>
          <h1 className="text-xl font-semibold">Usa GlyphAI con tu propio asistente</h1>
          <p className="mt-1 text-sm text-muted-foreground">
            Conecta GlyphLog a tu chat de IA (Claude, ChatGPT/Codex, Cursor…) y pregúntale por tu
            colección, pídele recomendaciones o que registre tu progreso. Usa el modelo y la
            suscripción que ya tienes.
          </p>
        </div>
      </div>

      <ol className="flex list-decimal flex-col gap-4 pl-5 text-sm">
        <li>
          <p>En tu cliente, añade un conector MCP remoto con esta URL:</p>
          <code className="mt-2 block rounded-md border border-border bg-muted px-3 py-2 font-mono text-xs">
            {mcpUrl}
          </code>
        </li>
        <li>
          <p>
            Añade la cabecera <code className="font-mono text-xs">Authorization</code> con tu token.
            Por ejemplo, en Claude Code (<code className="font-mono text-xs">.mcp.json</code>):
          </p>
          <pre className="mt-2 overflow-x-auto rounded-md border border-border bg-muted px-3 py-2 font-mono text-xs">
            {buildMcpConfig(origin, TOKEN_PLACEHOLDER)}
          </pre>
          <div className="mt-3 flex flex-wrap items-center gap-3">
            <Button type="button" variant="outline" size="sm" onClick={() => void handleCopy()}>
              {copyState === 'copied' ? (
                <Check className="h-4 w-4" />
              ) : (
                <Copy className="h-4 w-4" />
              )}
              Copiar configuración con mi token
            </Button>
            {copyState === 'copied' && (
              <span role="status" className="text-xs text-muted-foreground">
                Configuración copiada. No la compartas: da acceso a tu cuenta.
              </span>
            )}
            {copyState === 'error' && (
              <span role="alert" className="text-xs text-destructive">
                No se pudo copiar al portapapeles. Copia el ejemplo y sustituye el token a mano.
              </span>
            )}
          </div>
          <p className="mt-2 text-xs text-muted-foreground">
            El token caduca al poco tiempo. Si tu asistente empieza a dar errores de autenticación,
            vuelve a esta página y copia la configuración de nuevo.
          </p>
        </li>
        <li>
          <p>
            Abre un chat nuevo y pregunta, por ejemplo, «¿qué anime me recomiendas según mi
            colección?».
          </p>
        </li>
      </ol>
    </div>
  )
}
