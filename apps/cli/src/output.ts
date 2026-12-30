// Salida de la CLI: humana por defecto y `--json` para agentes y scripts.

import type { SeasonProgress } from "@glyphlog/api-client";

import type { CliDeps } from "./context.js";

export function printResult<T>(
  deps: CliDeps,
  value: T,
  json: boolean,
  human: (value: T) => string[],
): void {
  if (json) {
    deps.out(JSON.stringify(value, null, 2));
  } else {
    for (const line of human(value)) {
      deps.out(line);
    }
  }
}

const WIDTH = 42;

export function truncate(text: string, width = WIDTH): string {
  return text.length > width ? `${text.slice(0, width - 1)}…` : text;
}

export interface ProgressEntry {
  type?: string;
  status?: string;
  current_progress: number | null;
  progress_total: number | null;
  progress_unit: string | null;
  seasons?: SeasonProgress[] | null;
}

export function progressLabel(entry: ProgressEntry): string {
  // Una película se ve o no se ve: los visionados (0 o 1) no se muestran.
  if (entry.type === "movie") {
    const watched =
      entry.status === "completed" || (entry.current_progress ?? 0) >= 1;
    return watched ? "vista" : "sin ver";
  }
  if (entry.current_progress === null || entry.progress_unit === null) {
    return "—";
  }
  // Una serie con temporadas conocidas: se dice por dónde va dentro de la temporada.
  if (entry.type === "series") {
    const bySeason = seasonsLabel(entry);
    if (bySeason !== null) {
      return bySeason;
    }
  }
  const total = entry.progress_total !== null ? `/${entry.progress_total}` : "";
  return `${entry.current_progress}${total} ${entry.progress_unit}`;
}

/**
 * El progreso de una serie es un solo número (episodios vistos en total), así
 * que la temporada se deduce sumando las anteriores. La que se muestra es la
 * primera sin completar; no se entra en una temporada que aún no ha emitido nada.
 */
function seasonsLabel(entry: ProgressEntry): string | null {
  // Una temporada anunciada sin episodios todavía no dice por dónde va nadie.
  const seasons = entry.seasons?.filter((season) => season.episodes > 0);
  if (!seasons || seasons.length === 0) {
    return null;
  }
  const seen = Math.max(entry.current_progress ?? 0, 0);
  let start = 0;
  let pending = -1;
  for (let i = 0; i < seasons.length; i += 1) {
    const end = start + seasons[i].episodes;
    if (seen < end) {
      pending = i;
      break;
    }
    start = end;
  }

  if (pending === -1) {
    const last = seasons[seasons.length - 1];
    return seasonLabel(last, last.episodes);
  }

  const target = seasons[pending];
  if (pending > 0 && target.aired === 0) {
    const previous = seasons[pending - 1];
    return seasonLabel(previous, previous.episodes);
  }
  return seasonLabel(target, Math.min(seen - start, target.episodes));
}

function seasonLabel(season: SeasonProgress, seenInSeason: number): string {
  return `T${season.number}, ep. ${seenInSeason} de ${season.episodes}`;
}

export function ratingLabel(rating: number | null): string {
  return rating === null ? "—" : `${rating}/10`;
}
