import { useState, type FormEvent } from 'react'
import { Link } from 'react-router-dom'
import { PROFILE_SETTINGS_PATH } from '@/utils/profile-path'
import { Bot, Check, Copy, KeyRound } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { useCreateAssistantToken } from '@/hooks/use-devices'
import { getApiErrorMessage } from '@/utils/api-errors'
import { env } from '@/lib/env'
import { buildClaudeCommand, buildCodexConfig, buildMcpConfig } from '@/lib/mcp-config'

const TOKEN_PLACEHOLDER = '<tu_token>'
const DEFAULT_NAME = 'Mi asistente'

interface SnippetProps {
  title: string
  description: string
  code: string
}

function Snippet({ title, description, code }: SnippetProps) {
  const [state, setState] = useState<'idle' | 'copied' | 'error'>('idle')

  async function handleCopy(): Promise<void> {
    try {
      await navigator.clipboard.writeText(code)
      setState('copied')
    } catch {
      setState('error')
    }
  }

  return (
    <section className="flex flex-col gap-2" aria-label={title}>
      <div className="flex items-center justify-between gap-3">
        <div>
          <h3 className="text-sm font-medium">{title}</h3>
          <p className="text-xs text-muted-foreground">{description}</p>
        </div>
        <Button
          type="button"
          variant="outline"
          size="sm"
          onClick={() => void handleCopy()}
          aria-label={`Copiar ${title}`}
        >
          {state === 'copied' ? <Check className="h-4 w-4" /> : <Copy className="h-4 w-4" />}
          {state === 'copied' ? 'Copiado' : 'Copiar'}
        </Button>
      </div>
      <pre className="overflow-x-auto whitespace-pre-wrap break-all rounded-md border border-border bg-muted px-3 py-2 font-mono text-xs">
        {code}
      </pre>
      {state === 'error' && (
        <p role="alert" className="text-xs text-destructive">
          No se pudo copiar al portapapeles. Selecciona el texto y cópialo a mano.
        </p>
      )}
    </section>
  )
}

/**
 * Sustituye a las funciones de IA de la web cuando el servidor no tiene modelo
 * (VITE_ENABLE_GLYPHAI=false). GlyphAI se usa desde el chat del propio usuario
 * (Claude, Codex…) a través del servidor MCP, con su propia suscripción.
 *
 * El usuario crea un token de asistente (90 días, se renueva con el uso y se
 * revoca desde Perfil → Dispositivos). El token solo se muestra al crearlo.
 */
export function GlyphAIConnectPage() {
  const origin = window.location.origin
  const [name, setName] = useState(DEFAULT_NAME)
  const createToken = useCreateAssistantToken()
  const token = createToken.data?.device_token ?? TOKEN_PLACEHOLDER

  function handleSubmit(event: FormEvent<HTMLFormElement>): void {
    event.preventDefault()
    createToken.mutate(name.trim() || DEFAULT_NAME)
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
            {env.glyphaiEnabled
              ? 'Además del chat de GlyphLog, puedes conectar tu colección a tu propio asistente de IA'
              : 'El chat de GlyphAI no está disponible dentro de GlyphLog. Conecta GlyphLog a tu propio asistente de IA'}{' '}
            y pregúntale allí por tu colección, pídele recomendaciones o que registre tu progreso.
            Usa el modelo y la suscripción que ya tienes.
          </p>
        </div>
      </div>

      <ol className="flex list-decimal flex-col gap-6 pl-5 text-sm">
        <li>
          <div className="flex flex-col gap-3">
            <p>Crea un token para tu asistente.</p>
            {createToken.data ? (
              <div
                role="status"
                className="rounded-md border border-primary/30 bg-primary/5 px-3 py-2 text-xs"
              >
                Token «{createToken.data.device_name}» creado.{' '}
                <strong>Solo se muestra ahora</strong>: cópialo en tu asistente. Dura 90 días y se
                renueva cada vez que lo usas. Puedes revocarlo cuando quieras en{' '}
                <Link to={PROFILE_SETTINGS_PATH} className="underline">
                  tu perfil
                </Link>
                .
              </div>
            ) : (
              <form onSubmit={handleSubmit} className="flex flex-wrap items-end gap-3">
                <div className="flex flex-col gap-1.5">
                  <Label htmlFor="assistant-name">Nombre</Label>
                  <Input
                    id="assistant-name"
                    value={name}
                    maxLength={50}
                    onChange={(event) => setName(event.target.value)}
                    className="w-56"
                  />
                </div>
                <Button type="submit" disabled={createToken.isPending}>
                  <KeyRound className="h-4 w-4" />
                  {createToken.isPending ? 'Creando…' : 'Crear token'}
                </Button>
              </form>
            )}
            {createToken.error && (
              <p role="alert" className="text-xs text-destructive">
                {getApiErrorMessage(createToken.error, 'No se pudo crear el token.')}
              </p>
            )}
          </div>
        </li>

        <li>
          <div className="flex flex-col gap-4">
            <p>Añade GlyphLog a tu asistente. Elige el tuyo:</p>
            <Snippet
              title="Claude Code"
              description="Ejecuta este comando en una terminal."
              code={buildClaudeCommand(origin, token)}
            />
            <Snippet
              title="Codex (OpenAI)"
              description="Añádelo a ~/.codex/config.toml."
              code={buildCodexConfig(origin, token)}
            />
            <Snippet
              title="Otros clientes MCP (.mcp.json)"
              description="Cursor, Claude Desktop y clientes que acepten cabeceras en un conector HTTP."
              code={buildMcpConfig(origin, token)}
            />
            <p className="text-xs text-muted-foreground">
              ChatGPT en la web y Grok todavía no permiten conectar este tipo de conector con token.
            </p>
          </div>
        </li>

        <li>
          <div className="flex flex-col gap-2">
            <p>
              Abre una sesión nueva de tu asistente (en Claude Code, ejecuta{' '}
              <code className="rounded bg-muted px-1 font-mono text-xs">claude</code>) y pregúntale
              allí, por ejemplo, «¿qué anime me recomiendas según mi colección?».
            </p>
            <p className="text-xs text-muted-foreground">
              La conversación ocurre en tu asistente, no en esta página. Lo que cambie en tu
              colección lo verás en GlyphLog al recargar.
            </p>
          </div>
        </li>
      </ol>
    </div>
  )
}
