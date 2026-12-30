// Servidor MCP de GlyphLog.
//
// No hay ningún modelo aquí: cada tool llama a la API REST de GlyphLog con el
// token del usuario, igual que la web. La autenticación (JWT) viaja en la
// cabecera Authorization, así que los roles y permisos de la API aplican igual.

import {
  ApiError,
  ConfigError,
  GlyphLogClient,
  NO_TOKEN_HINT,
  resolveConfig,
  saveToken,
  type EntryStatus,
  type EntryType,
  type FetchLike,
} from "@glyphlog/api-client";
import { McpServer } from "@modelcontextprotocol/sdk/server/mcp.js";
import type { CallToolResult } from "@modelcontextprotocol/sdk/types.js";
import { z } from "zod";

export interface McpDeps {
  env: NodeJS.ProcessEnv;
  fetchImpl?: FetchLike;
  /**
   * En modo stdio la sesión se guarda en disco tras `login`. En modo HTTP cada
   * petición trae su propio token en la cabecera Authorization.
   */
  persistLogin: boolean;
  /** Token extraído de la cabecera Authorization de la petición HTTP entrante. */
  requestToken?: string;
}

const ENTRY_TYPE = z.enum(["anime", "manga", "game", "series", "movie"]);
const ENTRY_STATUS = z.enum([
  "watching",
  "completed",
  "on_hold",
  "dropped",
  "plan_to_watch",
]);

// El id va en la ruta de la petición: cualquier otra cosa podría llevar a otra ruta.
const ENTRY_ID = z.uuid();

function ok(value: unknown): CallToolResult {
  return {
    content: [{ type: "text", text: JSON.stringify(value, null, 2) }],
  };
}

function fail(error: unknown): CallToolResult {
  let message: string;
  if (error instanceof ApiError) {
    message = `Error ${error.status}: ${error.detail}`;
    if (error.isAuth) {
      message += ` ${NO_TOKEN_HINT}`;
    }
  } else if (error instanceof ConfigError) {
    message = error.message;
  } else if (error instanceof Error) {
    message = `Error: ${error.message}`;
  } else {
    message = "Error inesperado";
  }
  return { isError: true, content: [{ type: "text", text: message }] };
}

export function createServer(deps: McpDeps): McpServer {
  const server = new McpServer(
    { name: "glyphlog", version: "0.1.0" },
    { capabilities: { tools: {} } },
  );

  // Se resuelve en cada llamada para que un `login` reciente surta efecto
  // sin reiniciar el servidor.
  async function makeClient(): Promise<GlyphLogClient> {
    const config = await resolveConfig(deps.env);
    return new GlyphLogClient({
      apiUrl: config.apiUrl,
      accessToken: deps.requestToken ?? config.accessToken,
      fetchImpl: deps.fetchImpl,
    });
  }

  server.registerTool(
    "login",
    {
      title: "Iniciar sesión en GlyphLog",
      description:
        "Inicia sesión con email y contraseña. En modo local (stdio) guarda el token en la configuración local (~/.config/glyphlog/config.json). En modo HTTP el token se lee de la cabecera Authorization de cada petición y aquí solo se verifica.",
      inputSchema: {
        email: z.email(),
        password: z.string().min(1),
      },
    },
    async ({ email, password }) => {
      try {
        const config = await resolveConfig(deps.env);
        const client = new GlyphLogClient({
          apiUrl: config.apiUrl,
          fetchImpl: deps.fetchImpl,
        });
        const token = await client.login(email, password);
        if (deps.persistLogin) {
          const path = await saveToken(token.access_token, deps.env);
          return ok({
            message: `Sesión iniciada como ${email}. Token guardado en ${path}.`,
            token_type: token.token_type,
          });
        }
        return ok({
          message: `Credenciales correctas para ${email}. Configura la cabecera "Authorization: Bearer <access_token>" en tu cliente MCP.`,
          access_token: token.access_token,
          token_type: token.token_type,
        });
      } catch (error) {
        return fail(error);
      }
    },
  );

  server.registerTool(
    "get_profile",
    {
      title: "Perfil del usuario",
      description:
        "Devuelve el perfil del usuario autenticado (email, username, avatar, bio).",
    },
    async () => {
      try {
        const client = await makeClient();
        return ok(await client.getProfile());
      } catch (error) {
        return fail(error);
      }
    },
  );

  server.registerTool(
    "list_entries",
    {
      title: "Listar entradas",
      description:
        "Lista las entradas de la colección del usuario con filtros opcionales: tipo (anime/manga/game/series/movie), búsqueda por título, orden (created_at/title/rating, asc/desc) y paginación (page, limit).",
      inputSchema: {
        type: ENTRY_TYPE.optional(),
        search: z.string().optional(),
        sort_by: z.enum(["created_at", "title", "rating"]).optional(),
        sort_order: z.enum(["asc", "desc"]).optional(),
        page: z.number().int().min(1).optional(),
        limit: z.number().int().min(1).max(100).optional(),
      },
    },
    async (args) => {
      try {
        const client = await makeClient();
        return ok(await client.listEntries(args));
      } catch (error) {
        return fail(error);
      }
    },
  );

  server.registerTool(
    "get_entry",
    {
      title: "Detalle de una entrada",
      description: "Devuelve el detalle completo de una entrada por su UUID.",
      inputSchema: { id: ENTRY_ID },
    },
    async ({ id }) => {
      try {
        const client = await makeClient();
        return ok(await client.getEntry(id));
      } catch (error) {
        return fail(error);
      }
    },
  );

  server.registerTool(
    "create_entry",
    {
      title: "Crear entrada",
      description:
        "Añade una entrada a la colección. La unidad de progreso es fija según el tipo: episodios (anime), capítulos (manga), horas (game), episodios (series) o visionados (movie). El progreso de una serie es un único número: los episodios vistos en total, sumando todas sus temporadas. Una película solo admite los estados plan_to_watch, completed y dropped; marcarla como completed la da por vista.",
      inputSchema: {
        title: z.string().min(1).max(500),
        type: ENTRY_TYPE,
        status: ENTRY_STATUS,
        rating: z.number().min(1).max(10).optional(),
        year: z.number().int().min(1950).max(2100).optional(),
        notes: z.string().max(5000).optional(),
        cover_image_url: z.string().max(500).optional(),
        progress_total: z.number().min(0).optional(),
      },
    },
    async (args) => {
      try {
        const client = await makeClient();
        return ok(
          await client.createEntry(
            args as {
              title: string;
              type: EntryType;
              status: EntryStatus;
            },
          ),
        );
      } catch (error) {
        return fail(error);
      }
    },
  );

  server.registerTool(
    "update_entry",
    {
      title: "Actualizar entrada",
      description:
        "Actualiza campos de una entrada. Los campos ausentes no se tocan; los campos con null limpian el valor (rating, year, notes, cover_image). En una película solo se admiten los estados plan_to_watch, completed y dropped.",
      inputSchema: {
        id: ENTRY_ID,
        title: z.string().min(1).max(500).optional(),
        type: ENTRY_TYPE.optional(),
        status: ENTRY_STATUS.optional(),
        rating: z.number().min(1).max(10).nullable().optional(),
        year: z.number().int().min(1950).max(2100).nullable().optional(),
        notes: z.string().max(5000).nullable().optional(),
        cover_image: z.string().max(500).nullable().optional(),
        genres: z.array(z.string()).nullable().optional(),
        progress_total: z.number().min(0).nullable().optional(),
        current_progress: z.number().min(0).nullable().optional(),
      },
    },
    async ({ id, ...patch }) => {
      try {
        const client = await makeClient();
        return ok(await client.updateEntry(id, patch));
      } catch (error) {
        return fail(error);
      }
    },
  );

  server.registerTool(
    "delete_entry",
    {
      title: "Eliminar entrada",
      description: "Elimina una entrada de la colección por su UUID.",
      inputSchema: { id: ENTRY_ID },
    },
    async ({ id }) => {
      try {
        const client = await makeClient();
        await client.deleteEntry(id);
        return ok({ deleted: id });
      } catch (error) {
        return fail(error);
      }
    },
  );

  server.registerTool(
    "update_progress",
    {
      title: "Registrar progreso",
      description:
        'Fija el progreso actual de una entrada (episodios vistos, capítulos leídos, horas jugadas o visionados de una película). En una serie es un único número: los episodios vistos en total, sumando todas sus temporadas; si el episodio aún no se ha emitido, la API lo rechaza. Con mark_completed=true, al alcanzar el total la entrada pasa a "completed". Opcionalmente guarda una nota en el historial.',
      inputSchema: {
        id: ENTRY_ID,
        new_value: z.number().min(0),
        note: z.string().max(5000).optional(),
        mark_completed: z.boolean().optional(),
      },
    },
    async (args) => {
      try {
        const client = await makeClient();
        return ok(await client.updateProgress(args.id, args));
      } catch (error) {
        return fail(error);
      }
    },
  );

  server.registerTool(
    "stats_overview",
    {
      title: "Estadísticas de la colección",
      description:
        "Devuelve las métricas del dashboard: totales por tipo y estado, valoración media, tasa de completado, top géneros, progreso total, entradas por mes y racha actual.",
    },
    async () => {
      try {
        const client = await makeClient();
        return ok(await client.statsOverview());
      } catch (error) {
        return fail(error);
      }
    },
  );

  server.registerTool(
    "search_catalog",
    {
      title: "Buscar en catálogos externos",
      description:
        "Busca anime, manga, juegos, series o películas en AniList, IGDB y Trakt para encontrar el título, año, géneros y duración antes de añadirlo a la colección.",
      inputSchema: {
        query: z.string().min(3),
        type: ENTRY_TYPE.optional(),
      },
    },
    async ({ query, type }) => {
      try {
        const client = await makeClient();
        return ok(await client.searchExternal(query, type));
      } catch (error) {
        return fail(error);
      }
    },
  );

  server.registerTool(
    "game_playtime",
    {
      title: "Duración de un juego",
      description:
        "Consulta las horas aproximadas para completar un videojuego según IGDB.",
      inputSchema: { title: z.string().min(1) },
    },
    async ({ title }) => {
      try {
        const client = await makeClient();
        return ok(await client.gamePlaytime(title));
      } catch (error) {
        return fail(error);
      }
    },
  );

  return server;
}
