// Montaje del programa commander con todas las dependencias inyectables.

import { Command } from "commander";

import { registerAuthCommands } from "./commands/auth.js";
import { registerEntryCommands } from "./commands/entries.js";
import { registerMiscCommands } from "./commands/misc.js";
import type { CliDeps } from "./context.js";

export function createProgram(deps: CliDeps): Command {
  const program = new Command();
  program
    .name("glyphlog")
    .description(
      "CLI de GlyphLog: consulta y gestiona tu colección de anime, manga, juegos, series y películas desde la terminal",
    )
    .version("0.1.0")
    .configureOutput({
      writeOut: (text) => deps.out(text.replace(/\n$/, "")),
      writeErr: (text) => deps.err(text.replace(/\n$/, "")),
    })
    .exitOverride();

  registerAuthCommands(program, deps);
  registerEntryCommands(program, deps);
  registerMiscCommands(program, deps);
  return program;
}
