// Configuración local de las herramientas de GlyphLog (CLI y MCP).
//
// Se guarda en `$XDG_CONFIG_HOME/glyphlog/config.json` (por defecto
// `~/.config/glyphlog/config.json`) con permisos 600 porque contiene el token.
// Las variables de entorno tienen prioridad sobre el archivo:
//   GLYPHLOG_API_URL      — URL base de la API (default http://127.0.0.1:8001)
//   GLYPHLOG_ACCESS_TOKEN — token JWT (evita tener que hacer login)

import { chmod, mkdir, readFile, rm, writeFile } from "node:fs/promises";
import { homedir } from "node:os";
import { dirname, join } from "node:path";

export const DEFAULT_API_URL = "http://127.0.0.1:8001";

export interface GlyphLogConfig {
  apiUrl: string;
  accessToken?: string;
}

export interface ResolvedConfig {
  apiUrl: string;
  accessToken?: string;
  /** De dónde salió el token: env, archivo o undefined si no hay sesión. */
  tokenSource?: "env" | "file";
}

export function configDir(env: NodeJS.ProcessEnv = process.env): string {
  const xdg = env.XDG_CONFIG_HOME?.trim();
  return join(xdg || join(homedir(), ".config"), "glyphlog");
}

export function configPath(env: NodeJS.ProcessEnv = process.env): string {
  return join(configDir(env), "config.json");
}

export async function loadConfig(
  env: NodeJS.ProcessEnv = process.env,
): Promise<GlyphLogConfig | null> {
  try {
    const raw = await readFile(configPath(env), "utf8");
    const parsed = JSON.parse(raw) as Partial<GlyphLogConfig>;
    return {
      apiUrl:
        typeof parsed.apiUrl === "string" && parsed.apiUrl.trim() !== ""
          ? parsed.apiUrl.trim()
          : DEFAULT_API_URL,
      accessToken:
        typeof parsed.accessToken === "string" && parsed.accessToken !== ""
          ? parsed.accessToken
          : undefined,
    };
  } catch {
    return null;
  }
}

export async function saveConfig(
  config: GlyphLogConfig,
  env: NodeJS.ProcessEnv = process.env,
): Promise<string> {
  const path = configPath(env);
  await mkdir(dirname(path), { recursive: true });
  await writeFile(path, JSON.stringify(config, null, 2) + "\n", {
    encoding: "utf8",
    mode: 0o600,
  });
  await chmod(path, 0o600);
  return path;
}

export async function clearConfig(
  env: NodeJS.ProcessEnv = process.env,
): Promise<void> {
  await rm(configPath(env), { force: true });
}

/** Resuelve URL y token aplicando prioridad: variables de entorno > archivo. */
export async function resolveConfig(
  env: NodeJS.ProcessEnv = process.env,
): Promise<ResolvedConfig> {
  const file = await loadConfig(env);
  const envUrl = env.GLYPHLOG_API_URL?.trim();
  const envToken = env.GLYPHLOG_ACCESS_TOKEN?.trim();
  return {
    apiUrl: envUrl || file?.apiUrl || DEFAULT_API_URL,
    accessToken: envToken || file?.accessToken,
    tokenSource: envToken ? "env" : file?.accessToken ? "file" : undefined,
  };
}

export async function saveToken(
  accessToken: string,
  env: NodeJS.ProcessEnv = process.env,
): Promise<string> {
  const file = (await loadConfig(env)) ?? { apiUrl: DEFAULT_API_URL };
  return saveConfig({ ...file, accessToken }, env);
}
