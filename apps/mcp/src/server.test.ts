import { mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";

import { loadConfig, type FetchLike } from "@glyphlog/api-client";
import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { InMemoryTransport } from "@modelcontextprotocol/sdk/inMemory.js";
import type { CallToolResult } from "@modelcontextprotocol/sdk/types.js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { createServer } from "./server.js";

const ID = "7f9c2f4e-8a1b-4c3d-9e6f-1a2b3c4d5e6f";

interface Call {
  url: string;
  init?: { method?: string; headers?: Record<string, string>; body?: unknown };
}

function fakeFetch(
  handler: (call: Call) => { status: number; body?: unknown },
) {
  const calls: Call[] = [];
  const fetchImpl = vi.fn(async (input: string, init?: Call["init"]) => {
    const call: Call = { url: input, init };
    calls.push(call);
    const { status, body } = handler(call);
    const text = body === undefined ? "" : JSON.stringify(body);
    return {
      ok: status >= 200 && status < 300,
      status,
      json: async () => JSON.parse(text),
      text: async () => text,
    };
  }) as unknown as FetchLike & ReturnType<typeof vi.fn>;
  return { fetchImpl, calls };
}

let dir: string;
let env: NodeJS.ProcessEnv;

beforeEach(async () => {
  dir = await mkdtemp(join(tmpdir(), "glyphlog-mcp-"));
  env = {
    XDG_CONFIG_HOME: dir,
    GLYPHLOG_API_URL: "http://api.test:8001",
    GLYPHLOG_ACCESS_TOKEN: "token-de-prueba",
  };
});

afterEach(async () => {
  await rm(dir, { recursive: true, force: true });
});

async function setup(fetchImpl: FetchLike) {
  const server = createServer({ env, fetchImpl, persistLogin: true });
  const [clientTransport, serverTransport] =
    InMemoryTransport.createLinkedPair();
  await server.connect(serverTransport);
  const client = new Client({ name: "test-client", version: "0.0.1" });
  await client.connect(clientTransport);
  return client;
}

function asResult(result: unknown): CallToolResult {
  return result as CallToolResult;
}

function textOf(result: unknown): string {
  const first = asResult(result).content[0];
  return first.type === "text" ? first.text : "";
}

describe("servidor MCP de GlyphLog", () => {
  it("tools/list expone todas las tools", async () => {
    const { fetchImpl } = fakeFetch(() => ({ status: 200, body: {} }));
    const client = await setup(fetchImpl);
    const { tools } = await client.listTools();
    const names = tools.map((tool) => tool.name).sort();
    expect(names).toEqual(
      [
        "create_entry",
        "delete_entry",
        "game_playtime",
        "get_entry",
        "get_profile",
        "list_entries",
        "login",
        "search_catalog",
        "stats_overview",
        "update_entry",
        "update_progress",
      ].sort(),
    );
  });

  it("tools/call list_entries devuelve el JSON de la API y aplica filtros", async () => {
    const { fetchImpl, calls } = fakeFetch(() => ({
      status: 200,
      body: { entries: [], total: 0, page: 1, limit: 5, total_pages: 0 },
    }));
    const client = await setup(fetchImpl);
    const result = await client.callTool({
      name: "list_entries",
      arguments: { type: "anime", search: "frie", limit: 5 },
    });
    expect(asResult(result).isError).toBeFalsy();
    expect(JSON.parse(textOf(result)).total).toBe(0);
    expect(calls[0].url).toBe(
      "http://api.test:8001/api/v1/entries/?type=anime&search=frie&limit=5",
    );
    expect(calls[0].init?.headers?.Authorization).toBe(
      "Bearer token-de-prueba",
    );
  });

  it("tools/call update_progress envía new_value al endpoint de progreso", async () => {
    const { fetchImpl, calls } = fakeFetch(() => ({
      status: 200,
      body: { id: ID, current_progress: 12 },
    }));
    const client = await setup(fetchImpl);
    const result = await client.callTool({
      name: "update_progress",
      arguments: {
        id: ID,
        new_value: 12,
        note: "cap 12",
        mark_completed: true,
      },
    });
    expect(asResult(result).isError).toBeFalsy();
    expect(calls[0].url).toBe(
      `http://api.test:8001/api/v1/entries/${ID}/progress`,
    );
    expect(JSON.parse(calls[0].init?.body as string)).toEqual({
      new_value: 12,
      note: "cap 12",
      mark_completed: true,
    });
  });

  it("login guarda el token en la configuración local", async () => {
    const { fetchImpl, calls } = fakeFetch((call) => {
      if (call.url.endsWith("/api/v1/auth/login")) {
        return {
          status: 200,
          body: { access_token: "jwt-nuevo", token_type: "bearer" },
        };
      }
      return { status: 404, body: { detail: "Not Found" } };
    });
    delete env.GLYPHLOG_ACCESS_TOKEN;
    const client = await setup(fetchImpl);
    const result = await client.callTool({
      name: "login",
      arguments: { email: "a@b.co", password: "secreta" },
    });
    expect(asResult(result).isError).toBeFalsy();
    expect(calls[0].url).toBe("http://api.test:8001/api/v1/auth/login");
    await expect(loadConfig(env)).resolves.toMatchObject({
      accessToken: "jwt-nuevo",
    });
  });

  it("un 401 de la API se devuelve como isError con el detail y la pista", async () => {
    const { fetchImpl } = fakeFetch(() => ({
      status: 401,
      body: { detail: "Token expirado" },
    }));
    const client = await setup(fetchImpl);
    const result = await client.callTool({
      name: "stats_overview",
      arguments: {},
    });
    expect(asResult(result).isError).toBe(true);
    expect(textOf(result)).toContain("Error 401: Token expirado");
    expect(textOf(result)).toContain("glyphlog login");
  });

  it("el esquema valida los argumentos (new_value obligatorio)", async () => {
    const { fetchImpl, calls } = fakeFetch(() => ({ status: 200, body: {} }));
    const client = await setup(fetchImpl);
    const result = await client.callTool({
      name: "update_progress",
      arguments: { id: ID },
    });
    expect(asResult(result).isError).toBe(true);
    expect(calls).toHaveLength(0);
  });

  it("search_catalog exige una query de al menos 3 caracteres", async () => {
    const { fetchImpl, calls } = fakeFetch(() => ({
      status: 200,
      body: { results: [] },
    }));
    const client = await setup(fetchImpl);
    const result = await client.callTool({
      name: "search_catalog",
      arguments: { query: "ab" },
    });
    expect(asResult(result).isError).toBe(true);
    expect(calls).toHaveLength(0);
  });

  it("list_entries y search_catalog aceptan series y movie", async () => {
    const { fetchImpl, calls } = fakeFetch(() => ({
      status: 200,
      body: { entries: [], total: 0, page: 1, limit: 15, total_pages: 0, results: [] },
    }));
    const client = await setup(fetchImpl);
    const listed = await client.callTool({
      name: "list_entries",
      arguments: { type: "movie" },
    });
    expect(asResult(listed).isError).toBeFalsy();
    expect(calls[0].url).toBe("http://api.test:8001/api/v1/entries/?type=movie");

    const searched = await client.callTool({
      name: "search_catalog",
      arguments: { query: "severance", type: "series" },
    });
    expect(asResult(searched).isError).toBeFalsy();
    expect(calls[1].url).toBe(
      "http://api.test:8001/api/v1/external/search?q=severance&type=series",
    );
  });

  it("un tipo o una unidad desconocidos no rompen la salida", async () => {
    const { fetchImpl } = fakeFetch(() => ({
      status: 200,
      body: { id: ID, type: "kdrama", progress_unit: "temporadas" },
    }));
    const client = await setup(fetchImpl);
    const result = await client.callTool({
      name: "get_entry",
      arguments: { id: ID },
    });
    expect(asResult(result).isError).toBeFalsy();
    expect(JSON.parse(textOf(result))).toMatchObject({
      type: "kdrama",
      progress_unit: "temporadas",
    });
  });

  it("un id que no es un UUID no llega a la API", async () => {
    const { fetchImpl, calls } = fakeFetch(() => ({ status: 200, body: {} }));
    const client = await setup(fetchImpl);
    for (const [name, extra] of [
      ["get_entry", {}],
      ["update_entry", { title: "x" }],
      ["delete_entry", {}],
      ["update_progress", { new_value: 1 }],
    ] as const) {
      const result = await client.callTool({
        name,
        arguments: { id: "../users/me/export", ...extra },
      });
      expect(asResult(result).isError).toBe(true);
    }
    expect(calls).toHaveLength(0);
  });
});
