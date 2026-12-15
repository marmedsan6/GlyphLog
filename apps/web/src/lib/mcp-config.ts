// Ejemplos de configuración del conector MCP de GlyphLog para cada cliente.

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

/** Comando de Claude Code que registra el conector para el usuario. */
export function buildClaudeCommand(origin: string, token: string): string {
  return `claude mcp add --transport http --scope user glyphlog ${origin}/mcp --header "Authorization: Bearer ${token}"`
}

/** Bloque de `~/.codex/config.toml` para Codex (OpenAI). */
export function buildCodexConfig(origin: string, token: string): string {
  return [
    '[mcp_servers.glyphlog]',
    `url = "${origin}/mcp"`,
    `http_headers = { "Authorization" = "Bearer ${token}" }`,
  ].join('\n')
}
