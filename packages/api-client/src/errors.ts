// Errores del cliente: conservan el `detail` que devuelve la API de GlyphLog.

export class ApiError extends Error {
  readonly status: number;
  readonly detail: string;

  constructor(status: number, detail: string) {
    super(detail);
    this.name = "ApiError";
    this.status = status;
    this.detail = detail;
  }

  get isAuth(): boolean {
    return this.status === 401;
  }
}

/** Falta configuración local (token o URL de la API) para llamar a la API. */
export class ConfigError extends Error {
  constructor(message: string) {
    super(message);
    this.name = "ConfigError";
  }
}

export const NO_TOKEN_HINT =
  "No hay sesión iniciada. Ejecuta `glyphlog login <email>`, configura GLYPHLOG_ACCESS_TOKEN o pasa la cabecera Authorization.";
