import { describe, expect, it } from "vitest";

import { progressLabel } from "./output.js";

// Tres temporadas: la última está anunciada y todavía no ha emitido nada.
const SEASONS = [
  { number: 1, episodes: 8, aired: 8 },
  { number: 2, episodes: 10, aired: 10 },
  { number: 3, episodes: 10, aired: 0 },
];

const SERIES = {
  type: "series",
  status: "watching",
  current_progress: 12,
  progress_total: 28,
  progress_unit: "episodes",
  seasons: SEASONS,
};

describe("progressLabel", () => {
  it("mantiene el formato de un anime", () => {
    expect(
      progressLabel({
        type: "anime",
        status: "watching",
        current_progress: 12,
        progress_total: 28,
        progress_unit: "episodes",
      }),
    ).toBe("12/28 episodes");
  });

  it("sitúa una serie en la temporada y el episodio que toca", () => {
    // 8 de la T1 y 4 de la T2, contando el total de episodios vistos.
    expect(progressLabel(SERIES)).toBe("T2, ep. 4 de 10");
  });

  it("al completar una temporada pasa a la siguiente", () => {
    expect(progressLabel({ ...SERIES, current_progress: 8 })).toBe(
      "T2, ep. 0 de 10",
    );
  });

  it("no entra en una temporada que aún no ha emitido nada", () => {
    // T1 y T2 completas: la T3 está anunciada, así que se queda en la T2.
    expect(progressLabel({ ...SERIES, current_progress: 18 })).toBe(
      "T2, ep. 10 de 10",
    );
  });

  it("con la serie completa muestra la última temporada entera", () => {
    expect(
      progressLabel({
        ...SERIES,
        current_progress: 18,
        seasons: SEASONS.slice(0, 2),
      }),
    ).toBe("T2, ep. 10 de 10");
  });

  it("una temporada anunciada sin episodios no cuenta", () => {
    expect(
      progressLabel({
        type: "series",
        status: "completed",
        current_progress: 10,
        progress_total: 10,
        progress_unit: "episodes",
        seasons: [
          { number: 1, episodes: 10, aired: 10 },
          { number: 2, episodes: 0, aired: 0 },
        ],
      }),
    ).toBe("T1, ep. 10 de 10");
  });

  it("una serie sin temporadas se imprime como un anime", () => {
    expect(progressLabel({ ...SERIES, seasons: null })).toBe("12/28 episodes");
    expect(progressLabel({ ...SERIES, seasons: [] })).toBe("12/28 episodes");
  });

  it("una película se muestra vista o sin ver, sin 0/1", () => {
    const movie = {
      type: "movie",
      status: "plan_to_watch",
      current_progress: 0,
      progress_total: 1,
      progress_unit: "views",
      seasons: null,
    };
    expect(progressLabel(movie)).toBe("sin ver");
    expect(progressLabel({ ...movie, status: "completed" })).toBe("vista");
    expect(progressLabel({ ...movie, current_progress: 1 })).toBe("vista");
  });

  it("un tipo o una unidad desconocidos no rompen la salida", () => {
    expect(
      progressLabel({
        type: "kdrama",
        status: "watching",
        current_progress: 3,
        progress_total: 16,
        progress_unit: "seasons_watched",
      }),
    ).toBe("3/16 seasons_watched");
    expect(
      progressLabel({
        type: "kdrama",
        status: "watching",
        current_progress: null,
        progress_total: null,
        progress_unit: null,
      }),
    ).toBe("—");
  });
});
