import { describe, expect, it, vi } from "vitest";

import { GlyphLogClient } from "./client.js";
import { ApiError, ConfigError } from "./errors.js";
import type { EntryListItem } from "./types.js";

function fakeFetch(
  handler: (
    input: string,
    init?: {
      method?: string;
      headers?: Record<string, string>;
      body?: unknown;
    },
  ) => {
    status: number;
    body?: unknown;
  },
) {
  return vi.fn(
    async (
      input: string,
      init?: {
        method?: string;
        headers?: Record<string, string>;
        body?: unknown;
      },
    ) => {
      const { status, body } = handler(input, init);
      const text = body === undefined ? "" : JSON.stringify(body);
      return {
        ok: status >= 200 && status < 300,
        status,
        json: async () => JSON.parse(text),
        text: async () => text,
      };
    },
  );
}

const client = (fetchImpl: never | ReturnType<typeof fakeFetch>) =>
  new GlyphLogClient({
    apiUrl: "http://api.test:8001/",
    accessToken: "token-de-prueba",
    fetchImpl: fetchImpl as never,
  });

describe("GlyphLogClient", () => {
  it("login envía email y password sin cabecera Authorization", async () => {
    const fetchImpl = fakeFetch(() => ({
      status: 200,
      body: { access_token: "jwt-123", token_type: "bearer" },
    }));
    const result = await client(fetchImpl).login("a@b.co", "secreta");
    expect(result.access_token).toBe("jwt-123");
    const [url, init] = fetchImpl.mock.calls[0];
    expect(url).toBe("http://api.test:8001/api/v1/auth/login");
    expect(init?.method).toBe("POST");
    expect(init?.headers?.Authorization).toBeUndefined();
    expect(JSON.parse(init?.body as string)).toEqual({
      email: "a@b.co",
      password: "secreta",
    });
  });

  it("listEntries construye la query string solo con los parámetros dados", async () => {
    const fetchImpl = fakeFetch(() => ({
      status: 200,
      body: { entries: [], total: 0, page: 2, limit: 5, total_pages: 0 },
    }));
    await client(fetchImpl).listEntries({
      type: "anime",
      search: "naruto",
      sort_by: "title",
      sort_order: "asc",
      page: 2,
      limit: 5,
    });
    const [url, init] = fetchImpl.mock.calls[0];
    expect(url).toBe(
      "http://api.test:8001/api/v1/entries/?type=anime&search=naruto&sort_by=title&sort_order=asc&page=2&limit=5",
    );
    expect(init?.headers?.Authorization).toBe("Bearer token-de-prueba");
  });

  it("listEntries sin parámetros llama a la ruta sin query string", async () => {
    const fetchImpl = fakeFetch(() => ({
      status: 200,
      body: { entries: [], total: 0, page: 1, limit: 15, total_pages: 0 },
    }));
    await client(fetchImpl).listEntries();
    expect(fetchImpl.mock.calls[0][0]).toBe(
      "http://api.test:8001/api/v1/entries/",
    );
  });

  it("createEntry envía multipart/form-data con los campos del formulario", async () => {
    const fetchImpl = fakeFetch(() => ({ status: 201, body: { id: "1" } }));
    await client(fetchImpl).createEntry({
      title: "Frieren",
      type: "anime",
      status: "watching",
      rating: 9,
      year: 2023,
      progress_total: 28,
    });
    const [, init] = fetchImpl.mock.calls[0];
    const form = init?.body as FormData;
    expect(form.get("title")).toBe("Frieren");
    expect(form.get("type")).toBe("anime");
    expect(form.get("status")).toBe("watching");
    expect(form.get("rating")).toBe("9");
    expect(form.get("year")).toBe("2023");
    expect(form.get("progress_total")).toBe("28");
    // El Content-Type lo fija fetch con el boundary del multipart.
    expect(init?.headers?.["Content-Type"]).toBeUndefined();
  });

  it("updateProgress envía new_value, note y mark_completed", async () => {
    const fetchImpl = fakeFetch(() => ({ status: 200, body: { id: "e1" } }));
    await client(fetchImpl).updateProgress("e1", {
      new_value: 12,
      note: "cap 12",
      mark_completed: false,
    });
    const [url, init] = fetchImpl.mock.calls[0];
    expect(url).toBe("http://api.test:8001/api/v1/entries/e1/progress");
    expect(JSON.parse(init?.body as string)).toEqual({
      new_value: 12,
      note: "cap 12",
      mark_completed: false,
    });
  });

  it("deleteEntry devuelve null en 204", async () => {
    const fetchImpl = fakeFetch(() => ({ status: 204 }));
    await expect(client(fetchImpl).deleteEntry("e1")).resolves.toBeUndefined();
  });

  it("los errores conservan el detail de la API", async () => {
    const fetchImpl = fakeFetch(() => ({
      status: 422,
      body: { detail: "Input should be 'anime', 'manga' or 'game'" },
    }));
    const error = await client(fetchImpl)
      .listEntries({ type: "pelicula" as never })
      .catch((e: unknown) => e);
    expect(error).toBeInstanceOf(ApiError);
    expect((error as ApiError).status).toBe(422);
    expect((error as ApiError).detail).toContain("anime");
  });

  it("un 401 marca isAuth para poder reintentar el login", async () => {
    const fetchImpl = fakeFetch(() => ({
      status: 401,
      body: { detail: "Token expirado" },
    }));
    const error = await client(fetchImpl)
      .statsOverview()
      .catch((e: unknown) => e);
    expect((error as ApiError).isAuth).toBe(true);
  });

  it("sin token lanza ConfigError antes de llamar a la API", async () => {
    const fetchImpl = fakeFetch(() => ({ status: 200, body: {} }));
    const sinToken = new GlyphLogClient({
      apiUrl: "http://api.test:8001",
      fetchImpl: fetchImpl as never,
    });
    await expect(sinToken.getProfile()).rejects.toBeInstanceOf(ConfigError);
    expect(fetchImpl).not.toHaveBeenCalled();
  });

  it("el token por llamada tiene prioridad sobre el del cliente", async () => {
    const fetchImpl = fakeFetch(() => ({ status: 200, body: {} }));
    await client(fetchImpl).getProfile("otro-token");
    expect(fetchImpl.mock.calls[0][1]?.headers?.Authorization).toBe(
      "Bearer otro-token",
    );
  });

  it("searchExternal acepta los tipos series y movie", async () => {
    const fetchImpl = fakeFetch(() => ({ status: 200, body: { results: [] } }));
    await client(fetchImpl).searchExternal("dune", "movie");
    expect(fetchImpl.mock.calls[0][0]).toBe(
      "http://api.test:8001/api/v1/external/search?q=dune&type=movie",
    );
    await client(fetchImpl).searchExternal("severance", "series");
    expect(fetchImpl.mock.calls[1][0]).toBe(
      "http://api.test:8001/api/v1/external/search?q=severance&type=series",
    );
  });

  it("createEntry y updateEntry aceptan una película", async () => {
    const fetchImpl = fakeFetch(() => ({ status: 201, body: { id: "m1" } }));
    await client(fetchImpl).createEntry({
      title: "Dune",
      type: "movie",
      status: "completed",
      year: 2021,
    });
    const form = fetchImpl.mock.calls[0][1]?.body as FormData;
    expect(form.get("type")).toBe("movie");
    expect(form.get("status")).toBe("completed");

    await client(fetchImpl).updateEntry("m1", { status: "plan_to_watch" });
    expect(JSON.parse(fetchImpl.mock.calls[1][1]?.body as string)).toEqual({
      status: "plan_to_watch",
    });
  });

  it("un EntryListItem de una API anterior sigue encajando sin seasons", () => {
    const entry: EntryListItem = {
      id: "e1",
      title: "Frieren",
      type: "anime",
      status: "watching",
      rating: null,
      cover_image: null,
      genres: null,
      progress_unit: "episodes",
      progress_total: 28,
      current_progress: 12,
      created_at: "2026-01-01T00:00:00Z",
    };
    expect(entry.seasons).toBeUndefined();
  });

  it("no deja que un id salga de /entries/ hacia otra ruta de la API", async () => {
    const urls: string[] = [];
    const api = client(
      fakeFetch((input) => {
        urls.push(new URL(input).pathname);
        return { status: 200, body: {} };
      }),
    );
    const id = "../users/me/export?x=";
    await api.getEntry(id);
    await api.updateEntry(id, {});
    await api.deleteEntry(id);
    for (const url of urls) expect(url).toMatch(/^\/api\/v1\/entries\/[^/]+$/);
    expect(urls).toHaveLength(3);
  });
});

it("explica cómo superar el captcha a la CLI y a MCP", async () => {
  const fetchImpl = fakeFetch(() => ({
    status: 400,
    body: { code: "captcha_required", detail: "Captcha" },
  }));
  await expect(client(fetchImpl).login("a@b.co", "fixture")).rejects.toMatchObject({
    detail: "Espera 15 minutos o inicia sesión antes desde la web de GlyphLog.",
  });
});
