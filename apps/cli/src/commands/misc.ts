// Comandos varios: búsqueda en catálogos externos, playtime y estadísticas.

import type {
  EntryType,
  GamePlaytime,
  SearchResponse,
  StatsOverview,
} from "@glyphlog/api-client";
import { Command, InvalidArgumentError } from "commander";

import { buildContext, type CliDeps } from "../context.js";
import { guard } from "../errors.js";
import { printResult, truncate } from "../output.js";

const ENTRY_TYPES = ["anime", "manga", "game", "series", "movie"] as const;

function oneOf<T extends string>(
  value: string,
  allowed: readonly T[],
  label: string,
): T {
  if (!allowed.includes(value as T)) {
    throw new InvalidArgumentError(
      `${label} debe ser uno de: ${allowed.join(", ")}`,
    );
  }
  return value as T;
}

function humanSearch(response: SearchResponse): string[] {
  if (response.results.length === 0) {
    return ["Sin resultados."];
  }
  return response.results.map(
    (result) =>
      `${truncate(result.title, 40).padEnd(40)}  ${result.type.padEnd(6)}  ` +
      `${String(result.year ?? "—").padEnd(6)}  ${result.source.padEnd(8)}  ` +
      `${result.genres.slice(0, 3).join(", ")}`,
  );
}

function humanPlaytime(playtime: GamePlaytime): string[] {
  return [
    `${playtime.title}: ${playtime.playtime_hours ?? "sin datos de duración"}`,
  ];
}

function humanStats(stats: StatsOverview): string[] {
  const lines = [
    `Entradas: ${stats.total_entries}`,
    `Por tipo: ${Object.entries(stats.by_type)
      .map(([type, count]) => `${type}=${count}`)
      .join("  ")}`,
    `Por estado: ${Object.entries(stats.by_status)
      .map(([status, count]) => `${status}=${count}`)
      .join("  ")}`,
    `Valoración media: ${stats.avg_rating.toFixed(2)}/10`,
    `Tasa de completado: ${stats.completion_rate.toFixed(1)}%`,
    `Racha actual: ${stats.current_streak_days} días`,
  ];
  if (stats.top_genres.length > 0) {
    lines.push(
      `Top géneros: ${stats.top_genres
        .slice(0, 5)
        .map(([genre, count]) => `${genre} (${count})`)
        .join(", ")}`,
    );
  }
  return lines;
}

export function registerMiscCommands(program: Command, deps: CliDeps): void {
  program
    .command("search")
    .description(
      "Busca anime, manga, juegos, series o películas en los catálogos externos (AniList, IGDB, Trakt)",
    )
    .argument("<query>", "texto de búsqueda (mínimo 3 caracteres)")
    .option("--type <type>", `limitar a: ${ENTRY_TYPES.join(", ")}`)
    .option("--json", "salida JSON")
    .action(
      guard(
        deps,
        async (query: string, options: { type?: string; json?: boolean }) => {
          const { client } = await buildContext(deps);
          const response = await client.searchExternal(
            query,
            options.type
              ? (oneOf(options.type, ENTRY_TYPES, "--type") as EntryType)
              : undefined,
          );
          printResult(deps, response, options.json === true, humanSearch);
        },
      ),
    );

  program
    .command("playtime")
    .description(
      "Consulta las horas aproximadas de un videojuego (IGDB)",
    )
    .argument("<title>", "título del juego")
    .option("--json", "salida JSON")
    .action(
      guard(deps, async (title: string, options: { json?: boolean }) => {
        const { client } = await buildContext(deps);
        const playtime = await client.gamePlaytime(title);
        printResult(deps, playtime, options.json === true, humanPlaytime);
      }),
    );

  program
    .command("stats")
    .description("Muestra las estadísticas de tu colección")
    .option("--json", "salida JSON")
    .action(
      guard(deps, async (options: { json?: boolean }) => {
        const { client } = await buildContext(deps);
        const stats = await client.statsOverview();
        printResult(deps, stats, options.json === true, humanStats);
      }),
    );
}
