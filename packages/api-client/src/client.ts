// Cliente HTTP de la API REST de GlyphLog. No usa ningún modelo ni API externa:
// solo reenvía llamadas a la API con el token del usuario, igual que la web.

import { ApiError, ConfigError, NO_TOKEN_HINT } from "./errors.js";
import type {
  CreateEntryInput,
  Entry,
  EntryPage,
  EntryType,
  GamePlaytime,
  ListEntriesQuery,
  Profile,
  ProgressUpdateInput,
  SearchResponse,
  StatsOverview,
  TokenResponse,
  UpdateEntryInput,
} from "./types.js";

export type FetchLike = (
  input: string,
  init?: {
    method?: string;
    headers?: Record<string, string>;
    body?: unknown;
  },
) => Promise<{
  ok: boolean;
  status: number;
  json: () => Promise<unknown>;
  text: () => Promise<string>;
}>;

export interface ClientOptions {
  apiUrl: string;
  accessToken?: string;
  /** Gancho de pruebas: permite inyectar un fetch falso. */
  fetchImpl?: FetchLike;
}

export class GlyphLogClient {
  private readonly apiUrl: string;
  private accessToken?: string;
  private readonly fetchImpl: FetchLike;

  constructor(options: ClientOptions) {
    this.apiUrl = options.apiUrl.replace(/\/+$/, "");
    this.accessToken = options.accessToken;
    this.fetchImpl = options.fetchImpl ?? (fetch as unknown as FetchLike);
  }

  setAccessToken(token: string | undefined): void {
    this.accessToken = token;
  }

  get hasToken(): boolean {
    return this.accessToken !== undefined && this.accessToken !== "";
  }

  /** Login contra la API y devuelve el token emitido. No guarda nada en disco. */
  async login(email: string, password: string): Promise<TokenResponse> {
    return this.request<TokenResponse>("/api/v1/auth/login", {
      method: "POST",
      json: { email, password },
      auth: false,
    });
  }

  getProfile(token?: string): Promise<Profile> {
    return this.get("/api/v1/users/me", token);
  }

  listEntries(
    query: ListEntriesQuery = {},
    token?: string,
  ): Promise<EntryPage> {
    const params = new URLSearchParams();
    if (query.type) params.set("type", query.type);
    if (query.search) params.set("search", query.search);
    if (query.sort_by) params.set("sort_by", query.sort_by);
    if (query.sort_order) params.set("sort_order", query.sort_order);
    if (query.page !== undefined) params.set("page", String(query.page));
    if (query.limit !== undefined) params.set("limit", String(query.limit));
    const qs = params.toString();
    return this.get(`/api/v1/entries/${qs ? `?${qs}` : ""}`, token);
  }

  getEntry(id: string, token?: string): Promise<Entry> {
    return this.get(`/api/v1/entries/${encodeURIComponent(id)}`, token);
  }

  /** Crea la entrada como multipart/form-data, igual que el formulario web. */
  createEntry(input: CreateEntryInput, token?: string): Promise<Entry> {
    const form = new FormData();
    form.set("title", input.title);
    form.set("type", input.type);
    form.set("status", input.status);
    if (input.rating !== undefined) form.set("rating", String(input.rating));
    if (input.year !== undefined) form.set("year", String(input.year));
    if (input.notes !== undefined) form.set("notes", input.notes);
    if (input.cover_image_url !== undefined)
      form.set("cover_image_url", input.cover_image_url);
    if (input.progress_total !== undefined)
      form.set("progress_total", String(input.progress_total));
    return this.request<Entry>("/api/v1/entries/", {
      method: "POST",
      form,
      token,
    });
  }

  updateEntry(
    id: string,
    patch: UpdateEntryInput,
    token?: string,
  ): Promise<Entry> {
    return this.request<Entry>(`/api/v1/entries/${encodeURIComponent(id)}`, {
      method: "PUT",
      json: patch,
      token,
    });
  }

  async deleteEntry(id: string, token?: string): Promise<void> {
    await this.request<null>(`/api/v1/entries/${encodeURIComponent(id)}`, {
      method: "DELETE",
      token,
    });
  }

  updateProgress(
    id: string,
    update: ProgressUpdateInput,
    token?: string,
  ): Promise<Entry> {
    return this.request<Entry>(`/api/v1/entries/${encodeURIComponent(id)}/progress`, {
      method: "POST",
      json: {
        new_value: update.new_value,
        note: update.note,
        mark_completed: update.mark_completed ?? false,
      },
      token,
    });
  }

  statsOverview(token?: string): Promise<StatsOverview> {
    return this.get("/api/v1/stats/overview", token);
  }

  searchExternal(
    query: string,
    type?: EntryType,
    token?: string,
  ): Promise<SearchResponse> {
    const params = new URLSearchParams({ q: query });
    if (type) params.set("type", type);
    return this.get(`/api/v1/external/search?${params.toString()}`, token);
  }

  gamePlaytime(title: string, token?: string): Promise<GamePlaytime> {
    const params = new URLSearchParams({ title });
    return this.get(
      `/api/v1/external/games/playtime?${params.toString()}`,
      token,
    );
  }

  private get<T>(path: string, token?: string): Promise<T> {
    return this.request<T>(path, { method: "GET", token });
  }

  private requireToken(token?: string): string {
    const effective = token ?? this.accessToken;
    if (!effective) {
      throw new ConfigError(NO_TOKEN_HINT);
    }
    return effective;
  }

  private async request<T>(
    path: string,
    options: {
      method: string;
      json?: unknown;
      form?: FormData;
      token?: string;
      auth?: boolean;
    },
  ): Promise<T> {
    const headers: Record<string, string> = {};
    let body: unknown;
    if (options.json !== undefined) {
      headers["Content-Type"] = "application/json";
      body = JSON.stringify(options.json);
    } else if (options.form !== undefined) {
      // fetch pone el boundary del multipart; no fijar Content-Type a mano.
      body = options.form;
    }
    if (options.auth !== false) {
      headers.Authorization = `Bearer ${this.requireToken(options.token)}`;
    }
    const response = await this.fetchImpl(`${this.apiUrl}${path}`, {
      method: options.method,
      headers,
      body,
    });
    if (response.status === 204) {
      return null as T;
    }
    const text = await response.text();
    if (!response.ok) {
      throw new ApiError(response.status, parseDetail(text, response.status));
    }
    return (text ? JSON.parse(text) : null) as T;
  }
}

function parseDetail(text: string, status: number): string {
  try {
    const parsed = JSON.parse(text) as { detail?: unknown; code?: unknown };
    if (parsed.code === "captcha_required") {
      return "Espera 15 minutos o inicia sesión antes desde la web de GlyphLog.";
    }
    if (typeof parsed.detail === "string") return parsed.detail;
  } catch {
    // cuerpo no JSON
  }
  return text || `Error HTTP ${status}`;
}
