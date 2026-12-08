// Comandos de sesión: login, logout y whoami.

import {
  clearConfig,
  configPath,
  loadConfig,
  saveConfig,
  saveToken,
  DEFAULT_API_URL,
} from "@glyphlog/api-client";
import type { Command } from "commander";

import { buildContext, type CliDeps } from "../context.js";
import { guard } from "../errors.js";
import { askPassword } from "../password.js";

export function registerAuthCommands(program: Command, deps: CliDeps): void {
  program
    .command("login")
    .description("Inicia sesión en GlyphLog y guarda el token localmente")
    .argument("<email>", "email de tu cuenta")
    .option(
      "--password <password>",
      "contraseña (si falta, la pide enmascarada; en scripts usa GLYPHLOG_ACCESS_TOKEN)",
    )
    .option(
      "--api-url <url>",
      "URL base de la API; se guarda en la configuración",
    )
    .action(
      guard(
        deps,
        async (
          email: string,
          options: { password?: string; apiUrl?: string },
        ) => {
          if (options.apiUrl) {
            const existing = (await loadConfig(deps.env)) ?? {
              apiUrl: DEFAULT_API_URL,
            };
            await saveConfig({ ...existing, apiUrl: options.apiUrl }, deps.env);
          }
          const { client } = await buildContext(deps);
          const ask = deps.askPassword ?? askPassword;
          const password = options.password ?? (await ask("Contraseña: "));
          const token = await client.login(email, password);
          const path = await saveToken(token.access_token, deps.env);
          deps.out(`Sesión iniciada como ${email}.`);
          deps.out(`Token guardado en ${path}`);
        },
      ),
    );

  program
    .command("logout")
    .description("Cierra la sesión y borra el token local")
    .action(
      guard(deps, async () => {
        await clearConfig(deps.env);
        deps.out("Sesión cerrada.");
      }),
    );

  program
    .command("whoami")
    .description("Muestra el perfil del usuario autenticado")
    .action(
      guard(deps, async () => {
        const { client, config } = await buildContext(deps);
        const profile = await client.getProfile();
        deps.out(`API:     ${config.apiUrl}`);
        deps.out(`Email:   ${profile.email}`);
        deps.out(`Usuario: ${profile.username ?? "—"}`);
        deps.out(`ID:      ${profile.id}`);
      }),
    );

  program
    .command("config-path")
    .description("Muestra la ruta del archivo de configuración local")
    .action(() => {
      deps.out(configPath(deps.env));
    });
}
