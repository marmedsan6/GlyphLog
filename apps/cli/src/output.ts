// Salida de la CLI: humana por defecto y `--json` para agentes y scripts.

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

export function progressLabel(entry: {
  current_progress: number | null;
  progress_total: number | null;
  progress_unit: string | null;
}): string {
  if (entry.current_progress === null || entry.progress_unit === null) {
    return "—";
  }
  const total = entry.progress_total !== null ? `/${entry.progress_total}` : "";
  return `${entry.current_progress}${total} ${entry.progress_unit}`;
}

export function ratingLabel(rating: number | null): string {
  return rating === null ? "—" : `${rating}/10`;
}
