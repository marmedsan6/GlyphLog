// Transporte HTTP streamable para el MCP de GlyphLog.
//
// Modo stateless: cada POST /mcp crea su propio server + transporte y usa el
// token de la cabecera Authorization de esa petición, así varios usuarios
// pueden apuntar sus chats al mismo endpoint con su propio JWT.

import { createServer as createHttpServer } from "node:http";
import type { IncomingMessage, ServerResponse } from "node:http";

import { StreamableHTTPServerTransport } from "@modelcontextprotocol/sdk/server/streamableHttp.js";

import { createServer, type McpDeps } from "./server.js";

async function readBody(req: IncomingMessage): Promise<string> {
  const chunks: Buffer[] = [];
  for await (const chunk of req) {
    chunks.push(chunk as Buffer);
  }
  return Buffer.concat(chunks).toString("utf8");
}

function bearerOf(req: IncomingMessage): string | undefined {
  const header = req.headers.authorization;
  if (!header) return undefined;
  const [scheme, ...rest] = header.split(" ");
  if (scheme.toLowerCase() !== "bearer") return undefined;
  const token = rest.join(" ").trim();
  return token === "" ? undefined : token;
}

export function startHttpServer(
  deps: McpDeps,
  port: number,
  host = "127.0.0.1",
): Promise<number> {
  const httpServer = createHttpServer((req, res) => {
    void handle(req, res).catch((error: unknown) => {
      if (!res.headersSent) {
        res.writeHead(500, { "Content-Type": "application/json" });
      }
      res.end(
        JSON.stringify({
          error: error instanceof Error ? error.message : "Error interno",
        }),
      );
    });
  });

  async function handle(
    req: IncomingMessage,
    res: ServerResponse,
  ): Promise<void> {
    const path = (req.url ?? "").split("?")[0];
    if (path === "/health") {
      res.writeHead(200, { "Content-Type": "text/plain" });
      res.end("OK");
      return;
    }
    if (path !== "/mcp" || req.method !== "POST") {
      res.writeHead(path === "/mcp" ? 405 : 404, {
        "Content-Type": "application/json",
        Allow: "POST",
      });
      res.end(JSON.stringify({ error: "Usa POST /mcp" }));
      return;
    }
    const raw = await readBody(req);
    let parsed: unknown;
    try {
      parsed = JSON.parse(raw);
    } catch {
      res.writeHead(400, { "Content-Type": "application/json" });
      res.end(JSON.stringify({ error: "Cuerpo JSON inválido" }));
      return;
    }
    const server = createServer({
      ...deps,
      persistLogin: false,
      requestToken: bearerOf(req),
    });
    const transport = new StreamableHTTPServerTransport({
      sessionIdGenerator: undefined,
    });
    res.on("close", () => {
      void transport.close();
      void server.close();
    });
    await server.connect(transport);
    await transport.handleRequest(req, res, parsed);
  }

  return new Promise((resolve) => {
    httpServer.listen(port, host, () => {
      const address = httpServer.address();
      resolve(typeof address === "object" && address ? address.port : port);
    });
  });
}
