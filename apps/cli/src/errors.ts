// Reporte centralizado de errores para la CLI.

import { ApiError, ConfigError, NO_TOKEN_HINT } from "@glyphlog/api-client";

import type { CliDeps } from "./context.js";

/** Error interno usado para salir con código tras haber reportado el fallo. */
export class ExitError extends Error {
  readonly code: number;

  constructor(code: number) {
    super(`exit ${code}`);
    this.name = "ExitError";
    this.code = code;
  }
}

export function reportError(deps: CliDeps, error: unknown): void {
  if (error instanceof ApiError) {
    deps.err(`Error ${error.status}: ${error.detail}`);
    if (error.isAuth) {
      deps.err(NO_TOKEN_HINT);
    }
  } else if (error instanceof ConfigError) {
    deps.err(error.message);
  } else if (error instanceof Error) {
    deps.err(`Error: ${error.message}`);
  } else {
    deps.err("Error inesperado");
  }
}

/** Envuelve una acción para reportar errores y pedir salida con código 1. */
export function guard<A extends unknown[]>(
  deps: CliDeps,
  fn: (...args: A) => Promise<void>,
): (...args: A) => Promise<void> {
  return async (...args: A) => {
    try {
      await fn(...args);
    } catch (error) {
      reportError(deps, error);
      throw new ExitError(1);
    }
  };
}
