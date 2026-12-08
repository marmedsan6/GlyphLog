import { mkdtemp, readFile, rm, stat } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";

import { afterEach, beforeEach, describe, expect, it } from "vitest";

import {
  clearConfig,
  configPath,
  loadConfig,
  resolveConfig,
  saveToken,
} from "./config.js";

let dir: string;
let env: NodeJS.ProcessEnv;

beforeEach(async () => {
  dir = await mkdtemp(join(tmpdir(), "glyphlog-config-"));
  env = { XDG_CONFIG_HOME: dir };
});

afterEach(async () => {
  await rm(dir, { recursive: true, force: true });
});

describe("config local de GlyphLog", () => {
  it("saveToken guarda el token con permisos 600 y loadConfig lo recupera", async () => {
    const path = await saveToken("jwt-abc", env);
    expect(path).toBe(configPath(env));
    const mode = (await stat(path)).mode & 0o777;
    expect(mode).toBe(0o600);
    const raw = JSON.parse(await readFile(path, "utf8"));
    expect(raw.accessToken).toBe("jwt-abc");
    await expect(loadConfig(env)).resolves.toEqual({
      apiUrl: "http://127.0.0.1:8001",
      accessToken: "jwt-abc",
    });
  });

  it("resolveConfig da prioridad a las variables de entorno sobre el archivo", async () => {
    await saveToken("token-archivo", env);
    const resolved = await resolveConfig({
      ...env,
      GLYPHLOG_API_URL: "https://glyphlog.example.com",
      GLYPHLOG_ACCESS_TOKEN: "token-env",
    });
    expect(resolved).toEqual({
      apiUrl: "https://glyphlog.example.com",
      accessToken: "token-env",
      tokenSource: "env",
    });
  });

  it("resolveConfig usa el archivo cuando no hay variables y marca la fuente", async () => {
    await saveToken("token-archivo", env);
    await expect(resolveConfig(env)).resolves.toEqual({
      apiUrl: "http://127.0.0.1:8001",
      accessToken: "token-archivo",
      tokenSource: "file",
    });
  });

  it("sin archivo ni variables devuelve la URL por defecto sin token", async () => {
    await expect(resolveConfig(env)).resolves.toEqual({
      apiUrl: "http://127.0.0.1:8001",
      accessToken: undefined,
      tokenSource: undefined,
    });
  });

  it("clearConfig elimina el archivo", async () => {
    await saveToken("jwt-abc", env);
    await clearConfig(env);
    await expect(loadConfig(env)).resolves.toBeNull();
  });
});
