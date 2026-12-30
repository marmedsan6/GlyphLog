import { mkdtemp, readFile, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";

import { loadConfig, type FetchLike } from "@glyphlog/api-client";
import { CommanderError } from "commander";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { CliDeps } from "./context.js";
import { ExitError } from "./errors.js";
import { createProgram } from "./program.js";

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
let outLines: string[];
let errLines: string[];
let deps: CliDeps;
let env: NodeJS.ProcessEnv;

beforeEach(async () => {
  dir = await mkdtemp(join(tmpdir(), "glyphlog-cli-"));
  outLines = [];
  errLines = [];
  env = {
    XDG_CONFIG_HOME: dir,
    GLYPHLOG_API_URL: "http://api.test:8001",
    GLYPHLOG_ACCESS_TOKEN: "token-env",
  };
});

afterEach(async () => {
  await rm(dir, { recursive: true, force: true });
});

function makeDeps(fetchImpl: FetchLike): CliDeps {
  return {
    env,
    out: (line) => outLines.push(line),
    err: (line) => errLines.push(line),
    fetchImpl,
    askPassword: async () => "secreta",
    confirm: async () => true,
  };
}

async function run(fetchImpl: FetchLike, args: string[]): Promise<void> {
  deps = makeDeps(fetchImpl);
  const program = createProgram(deps);
  try {
    await program.parseAsync(["node", "glyphlog", ...args]);
  } catch (error) {
    if (!(error instanceof ExitError) && !(error instanceof CommanderError)) {
      throw error;
    }
  }
}

describe("CLI glyphlog", () => {
  it("entries list --json devuelve la página como JSON y aplica los filtros", async () => {
    const { fetchImpl, calls } = fakeFetch(() => ({
      status: 200,
      body: {
        entries: [
          {
            id: "e1",
            title: "Frieren",
            type: "anime",
            status: "watching",
            rating: 9,
            cover_image: null,
            genres: ["fantasía"],
            progress_unit: "episodes",
            progress_total: 28,
            current_progress: 12,
            created_at: "2026-01-01T00:00:00Z",
          },
        ],
        total: 1,
        page: 1,
        limit: 15,
        total_pages: 1,
      },
    }));
    await run(fetchImpl, [
      "entries",
      "list",
      "--type",
      "anime",
      "--search",
      "frie",
      "--json",
    ]);
    expect(calls[0].url).toBe(
      "http://api.test:8001/api/v1/entries/?type=anime&search=frie",
    );
    expect(calls[0].init?.headers?.Authorization).toBe("Bearer token-env");
    const parsed = JSON.parse(outLines[0]) as { total: number };
    expect(parsed.total).toBe(1);
  });

  it("usa el token guardado en la configuración local cuando no hay env", async () => {
    delete env.GLYPHLOG_ACCESS_TOKEN;
    const { fetchImpl, calls } = fakeFetch(() => ({
      status: 200,
      body: { entries: [], total: 0, page: 1, limit: 15, total_pages: 0 },
    }));
    // Simula una sesión previa guardada en disco.
    const login = fakeFetch(() => ({
      status: 200,
      body: { access_token: "token-archivo", token_type: "bearer" },
    }));
    await run(login.fetchImpl, ["login", "a@b.co", "--password", "secreta"]);
    expect(outLines.some((line) => line.includes("Sesión iniciada"))).toBe(
      true,
    );
    await run(fetchImpl, ["entries", "list", "--json"]);
    expect(calls[0].init?.headers?.Authorization).toBe("Bearer token-archivo");
  });

  it("login guarda el token en la config local con el email pedido", async () => {
    const { fetchImpl, calls } = fakeFetch((call) => {
      if (call.url.endsWith("/api/v1/auth/login")) {
        return {
          status: 200,
          body: { access_token: "jwt-123", token_type: "bearer" },
        };
      }
      return { status: 404, body: { detail: "Not Found" } };
    });
    await run(fetchImpl, ["login", "a@b.co", "--password", "secreta"]);
    expect(calls[0].url).toBe("http://api.test:8001/api/v1/auth/login");
    expect(JSON.parse(calls[0].init?.body as string)).toEqual({
      email: "a@b.co",
      password: "secreta",
    });
    const saved = await loadConfig(env);
    expect(saved?.accessToken).toBe("jwt-123");
    expect(outLines.some((line) => line.includes("Sesión iniciada"))).toBe(
      true,
    );
  });

  it("login sin --password usa el prompt inyectado", async () => {
    const { fetchImpl, calls } = fakeFetch(() => ({
      status: 200,
      body: { access_token: "jwt-xyz", token_type: "bearer" },
    }));
    await run(fetchImpl, ["login", "a@b.co"]);
    expect(JSON.parse(calls[0].init?.body as string).password).toBe("secreta");
  });

  it("progress envía new_value y mark_completed", async () => {
    const { fetchImpl, calls } = fakeFetch(() => ({
      status: 200,
      body: { id: "e1", title: "Frieren" },
    }));
    await run(fetchImpl, ["progress", "e1", "12", "--complete", "--json"]);
    expect(calls[0].url).toBe(
      "http://api.test:8001/api/v1/entries/e1/progress",
    );
    expect(JSON.parse(calls[0].init?.body as string)).toEqual({
      new_value: 12,
      note: undefined,
      mark_completed: true,
    });
  });

  it("stats imprime el resumen legible", async () => {
    const { fetchImpl } = fakeFetch(() => ({
      status: 200,
      body: {
        total_entries: 2,
        by_type: { anime: 2, manga: 0, game: 0 },
        by_status: { watching: 2 },
        avg_rating: 8.5,
        avg_rating_by_type: { anime: 8.5 },
        completion_rate: 0,
        completion_rate_by_type: { anime: 0 },
        top_genres: [["fantasía", 2]],
        rating_distribution: { 8: 1, 9: 1 },
        total_progress: { episodes: 30 },
        entries_by_month: [["2026-01", 2]],
        current_streak_days: 3,
      },
    }));
    await run(fetchImpl, ["stats"]);
    expect(outLines.join("\n")).toContain("Entradas: 2");
    expect(outLines.join("\n")).toContain("Racha actual: 3 días");
  });

  it("un 401 reporta el error y la pista de login", async () => {
    const { fetchImpl } = fakeFetch(() => ({
      status: 401,
      body: { detail: "Token expirado" },
    }));
    env.GLYPHLOG_ACCESS_TOKEN = "caducado";
    await run(fetchImpl, ["stats", "--json"]);
    expect(errLines.join("\n")).toContain("Error 401: Token expirado");
    expect(errLines.join("\n")).toContain("glyphlog login");
  });

  it("entries add con un tipo inválido falla sin llamar a la API", async () => {
    const { fetchImpl, calls } = fakeFetch(() => ({ status: 200, body: {} }));
    await run(fetchImpl, [
      "entries",
      "add",
      "--title",
      "X",
      "--type",
      "pelicula",
      "--status",
      "watching",
    ]);
    expect(calls).toHaveLength(0);
    expect(errLines.join("\n")).toContain("anime, manga, game");
  });

  it("entries rm sin --yes pide confirmación y cancela si se niega", async () => {
    const { fetchImpl, calls } = fakeFetch((call) => {
      if (call.init?.method === "DELETE") return { status: 204 };
      return {
        status: 200,
        body: { id: "e1", title: "Frieren" },
      };
    });
    deps = makeDeps(fetchImpl);
    deps.confirm = async () => false;
    const program = createProgram(deps);
    await program.parseAsync(["node", "glyphlog", "entries", "rm", "e1"]);
    expect(calls.some((call) => call.init?.method === "DELETE")).toBe(false);
    expect(outLines.join("\n")).toContain("Cancelado");
  });

  it("search envía q y type y imprime resultados", async () => {
    const { fetchImpl, calls } = fakeFetch(() => ({
      status: 200,
      body: {
        results: [
          {
            title: "Frieren",
            year: 2023,
            cover_image: null,
            type: "anime",
            source: "anilist",
            progress_total: "28",
            slug: "frieren",
            genres: ["Fantasy"],
          },
        ],
      },
    }));
    await run(fetchImpl, ["search", "frieren", "--type", "anime"]);
    expect(calls[0].url).toBe(
      "http://api.test:8001/api/v1/external/search?q=frieren&type=anime",
    );
    expect(outLines.join("\n")).toContain("Frieren");
  });

  it("entries add acepta series y movie", async () => {
    const { fetchImpl, calls } = fakeFetch(() => ({
      status: 201,
      body: { id: "e1", title: "Severance" },
    }));
    await run(fetchImpl, [
      "entries",
      "add",
      "--title",
      "Severance",
      "--type",
      "series",
      "--status",
      "watching",
      "--progress-total",
      "19",
    ]);
    expect((calls[0].init?.body as FormData).get("type")).toBe("series");

    await run(fetchImpl, [
      "entries",
      "add",
      "--title",
      "Dune",
      "--type",
      "movie",
      "--status",
      "completed",
    ]);
    expect((calls[1].init?.body as FormData).get("type")).toBe("movie");
  });

  it("entries list pinta series por temporada y películas como vistas, sin romperse", async () => {
    const { fetchImpl } = fakeFetch(() => ({
      status: 200,
      body: {
        entries: [
          {
            id: "s1",
            title: "Severance",
            type: "series",
            status: "watching",
            rating: null,
            cover_image: null,
            genres: null,
            progress_unit: "episodes",
            progress_total: 19,
            current_progress: 12,
            seasons: [
              { number: 1, episodes: 9, aired: 9 },
              { number: 2, episodes: 10, aired: 10 },
            ],
            created_at: "2026-01-01T00:00:00Z",
          },
          {
            id: "m1",
            title: "Dune",
            type: "movie",
            status: "completed",
            rating: 8,
            cover_image: null,
            genres: null,
            progress_unit: "views",
            progress_total: 1,
            current_progress: 1,
            seasons: null,
            created_at: "2026-01-01T00:00:00Z",
          },
          {
            id: "m2",
            title: "Dune: Parte dos",
            type: "movie",
            status: "plan_to_watch",
            rating: null,
            cover_image: null,
            genres: null,
            progress_unit: "views",
            progress_total: 1,
            current_progress: 0,
            seasons: null,
            created_at: "2026-01-01T00:00:00Z",
          },
        ],
        total: 3,
        page: 1,
        limit: 15,
        total_pages: 1,
      },
    }));
    await run(fetchImpl, ["entries", "list"]);
    const out = outLines.join("\n");
    expect(out).toContain("T2, ep. 3 de 10");
    expect(out).toContain("vista");
    expect(out).toContain("sin ver");
  });

  it("un tipo o una unidad de progreso desconocidos no rompen la lista", async () => {
    const { fetchImpl } = fakeFetch(() => ({
      status: 200,
      body: {
        entries: [
          {
            id: "x1",
            title: "Algo raro",
            type: "kdrama",
            status: "watching",
            rating: null,
            cover_image: null,
            genres: null,
            progress_unit: "temporadas",
            progress_total: 16,
            current_progress: 3,
            created_at: "2026-01-01T00:00:00Z",
          },
        ],
        total: 1,
        page: 1,
        limit: 15,
        total_pages: 1,
      },
    }));
    await run(fetchImpl, ["entries", "list"]);
    expect(outLines.join("\n")).toContain("3/16 temporadas");
  });
});
