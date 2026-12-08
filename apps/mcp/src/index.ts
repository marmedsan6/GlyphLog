#!/usr/bin/env node
// Punto de entrada de `glyphlog-mcp`.
//
//   glyphlog-mcp            → transporte stdio (para clientes MCP locales)
//   glyphlog-mcp --http     → servidor HTTP streamable en /mcp (puerto 8787)
//   glyphlog-mcp --http --port 9000

import { StdioServerTransport } from "@modelcontextprotocol/sdk/server/stdio.js";

import { startHttpServer } from "./http.js";
import { createServer } from "./server.js";

const USAGE = `glyphlog-mcp — servidor MCP de GlyphLog

Uso:
  glyphlog-mcp                  Transporte stdio (clientes MCP locales)
  glyphlog-mcp --http [puerto]  Servidor HTTP streamable en http://127.0.0.1:<puerto>/mcp
  glyphlog-mcp --http --port <puerto> --host <ip>   (en Docker: GLYPHLOG_MCP_BIND=0.0.0.0)

Configuración (modo stdio):
  GLYPHLOG_API_URL       URL base de la API (default http://127.0.0.1:8001)
  GLYPHLOG_ACCESS_TOKEN  JWT de sesión (alternativa a la tool login)
  ~/.config/glyphlog/config.json  token guardado por la tool login

En modo HTTP cada petición debe traer la cabecera
  Authorization: Bearer <access_token>
`;

async function main(): Promise<void> {
  const args = process.argv.slice(2);
  if (args.includes("--help") || args.includes("-h")) {
    process.stdout.write(USAGE);
    return;
  }

  if (args[0] === "--http") {
    let port = 8787;
    const portFlag = args.indexOf("--port");
    if (portFlag !== -1 && args[portFlag + 1]) {
      port = Number.parseInt(args[portFlag + 1], 10);
    } else if (args[1] && /^\d+$/.test(args[1])) {
      port = Number.parseInt(args[1], 10);
    }
    if (!Number.isInteger(port) || port <= 0 || port > 65535) {
      throw new Error(`Puerto HTTP inválido: ${args.join(" ")}`);
    }
    const hostFlag = args.indexOf("--host");
    const host =
      (hostFlag !== -1 && args[hostFlag + 1]) ||
      process.env.GLYPHLOG_MCP_BIND ||
      "127.0.0.1";
    const bound = await startHttpServer(
      { env: process.env, persistLogin: false },
      port,
      host,
    );
    console.error(
      `glyphlog-mcp (HTTP) escuchando en http://${host}:${bound}/mcp`,
    );
    return;
  }

  const server = createServer({ env: process.env, persistLogin: true });
  await server.connect(new StdioServerTransport());
  console.error("glyphlog-mcp (stdio) listo");
}

main().catch((error: unknown) => {
  console.error(error);
  process.exitCode = 1;
});
