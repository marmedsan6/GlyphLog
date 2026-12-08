// Resolución del cliente de API a partir de la configuración local y el entorno.

import {
  GlyphLogClient,
  resolveConfig,
  type FetchLike,
  type ResolvedConfig,
} from "@glyphlog/api-client";

export interface CliDeps {
  env: NodeJS.ProcessEnv;
  out: (line: string) => void;
  err: (line: string) => void;
  fetchImpl?: FetchLike;
  askPassword?: (prompt: string) => Promise<string>;
  confirm?: (question: string) => Promise<boolean>;
}

export interface CliContext {
  client: GlyphLogClient;
  config: ResolvedConfig;
}

export async function buildContext(deps: CliDeps): Promise<CliContext> {
  const config = await resolveConfig(deps.env);
  const client = new GlyphLogClient({
    apiUrl: config.apiUrl,
    accessToken: config.accessToken,
    fetchImpl: deps.fetchImpl,
  });
  return { client, config };
}
