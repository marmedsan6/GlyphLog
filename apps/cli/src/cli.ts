#!/usr/bin/env node
// Punto de entrada del binario `glyphlog`.

import { CommanderError } from "commander";

import { ExitError } from "./errors.js";
import { askConfirm, askPassword } from "./password.js";
import { createProgram } from "./program.js";

async function main(): Promise<void> {
  const program = createProgram({
    env: process.env,
    out: (line) => process.stdout.write(`${line}\n`),
    err: (line) => process.stderr.write(`${line}\n`),
    askPassword,
    confirm: askConfirm,
  });
  try {
    await program.parseAsync(process.argv);
  } catch (error) {
    if (error instanceof CommanderError) {
      // --help y errores de uso de commander ya los ha impreso el programa.
      process.exit(error.exitCode);
    }
    if (error instanceof ExitError) {
      process.exitCode = error.code;
      return;
    }
    throw error;
  }
}

main().catch((error: unknown) => {
  console.error(error);
  process.exitCode = 1;
});
