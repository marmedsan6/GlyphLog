// Comandos de la colección: entries list/show/add/update/rm y progress.

import type {
  Entry,
  EntryPage,
  EntryStatus,
  EntryType,
  UpdateEntryInput,
} from "@glyphlog/api-client";
import { Command, InvalidArgumentError } from "commander";

import { buildContext, type CliDeps } from "../context.js";
import { guard } from "../errors.js";
import {
  printResult,
  progressLabel,
  ratingLabel,
  truncate,
} from "../output.js";
import { askConfirm } from "../password.js";

const ENTRY_TYPES = ["anime", "manga", "game", "series", "movie"] as const;
const ENTRY_STATUSES = [
  "watching",
  "completed",
  "on_hold",
  "dropped",
  "plan_to_watch",
] as const;
const SORT_FIELDS = ["created_at", "title", "rating"] as const;
const SORT_ORDERS = ["asc", "desc"] as const;

function oneOf<T extends string>(
  value: string,
  allowed: readonly T[],
  label: string,
): T {
  if (!allowed.includes(value as T)) {
    throw new InvalidArgumentError(
      `${label} debe ser uno de: ${allowed.join(", ")}`,
    );
  }
  return value as T;
}

function integerOption(label: string) {
  return (value: string): number => {
    const parsed = Number.parseInt(value, 10);
    if (Number.isNaN(parsed)) {
      throw new InvalidArgumentError(`${label} debe ser un entero`);
    }
    return parsed;
  };
}

function floatOption(label: string) {
  return (value: string): number => {
    const parsed = Number.parseFloat(value);
    if (Number.isNaN(parsed)) {
      throw new InvalidArgumentError(`${label} debe ser un número`);
    }
    return parsed;
  };
}

function humanEntryList(page: EntryPage): string[] {
  const lines = page.entries.map(
    (entry) =>
      `${truncate(entry.title).padEnd(42)}  ${entry.type.padEnd(6)}  ` +
      `${entry.status.padEnd(13)}  ${progressLabel(entry).padEnd(20)}  ${ratingLabel(entry.rating)}`,
  );
  lines.push(
    `Página ${page.page} de ${page.total_pages} · ${page.total} entradas en total`,
  );
  return lines;
}

function humanEntry(entry: Entry): string[] {
  return [
    `${entry.title} (${entry.id})`,
    `  tipo:            ${entry.type}`,
    `  estado:          ${entry.status}`,
    `  progreso:        ${progressLabel(entry)}`,
    `  valoración:      ${ratingLabel(entry.rating)}`,
    `  año:             ${entry.year ?? "—"}`,
    `  géneros:         ${entry.genres?.join(", ") ?? "—"}`,
    `  portada:         ${entry.cover_image ?? "—"}`,
    `  notas:           ${entry.notes ?? "—"}`,
    `  historial:       ${entry.has_history ? "sí" : "no"}`,
    `  creada:          ${entry.created_at}`,
    `  actualizada:     ${entry.updated_at}`,
  ];
}

export function registerEntryCommands(program: Command, deps: CliDeps): void {
  const entries = program
    .command("entries")
    .description("Lista, crea, edita y borra entradas de tu colección");

  entries
    .command("list")
    .description("Lista tus entradas con filtros y paginación")
    .option("--type <type>", `filtrar por tipo: ${ENTRY_TYPES.join(", ")}`)
    .option("--search <text>", "buscar por título")
    .option("--sort-by <field>", `ordenar por: ${SORT_FIELDS.join(", ")}`)
    .option("--sort-order <order>", `dirección: ${SORT_ORDERS.join(", ")}`)
    .option("--page <n>", "página (empieza en 1)", integerOption("--page"))
    .option("--limit <n>", "resultados por página", integerOption("--limit"))
    .option("--json", "salida JSON (para scripts y agentes)")
    .action(
      guard(
        deps,
        async (options: {
          type?: string;
          search?: string;
          sortBy?: string;
          sortOrder?: string;
          page?: number;
          limit?: number;
          json?: boolean;
        }) => {
          const { client } = await buildContext(deps);
          const page = await client.listEntries({
            type: options.type
              ? oneOf(options.type, ENTRY_TYPES, "--type")
              : undefined,
            search: options.search,
            sort_by: options.sortBy
              ? oneOf(options.sortBy, SORT_FIELDS, "--sort-by")
              : undefined,
            sort_order: options.sortOrder
              ? oneOf(options.sortOrder, SORT_ORDERS, "--sort-order")
              : undefined,
            page: options.page,
            limit: options.limit,
          });
          printResult(deps, page, options.json === true, humanEntryList);
        },
      ),
    );

  entries
    .command("show")
    .description("Muestra el detalle de una entrada")
    .argument("<id>", "UUID de la entrada")
    .option("--json", "salida JSON")
    .action(
      guard(deps, async (id: string, options: { json?: boolean }) => {
        const { client } = await buildContext(deps);
        const entry = await client.getEntry(id);
        printResult(deps, entry, options.json === true, humanEntry);
      }),
    );

  entries
    .command("add")
    .description("Añade una entrada a tu colección")
    .requiredOption("--title <title>", "título de la entrada")
    .requiredOption("--type <type>", `tipo: ${ENTRY_TYPES.join(", ")}`)
    .requiredOption("--status <status>", `estado: ${ENTRY_STATUSES.join(", ")}`)
    .option("--rating <n>", "valoración de 1 a 10", floatOption("--rating"))
    .option("--year <n>", "año de lanzamiento", integerOption("--year"))
    .option("--notes <text>", "notas personales")
    .option("--cover-image-url <url>", "URL de la portada")
    .option(
      "--progress-total <n>",
      "total de progreso (episodios, capítulos, horas o visionados según el tipo)",
      floatOption("--progress-total"),
    )
    .option("--json", "salida JSON")
    .action(
      guard(
        deps,
        async (options: {
          title: string;
          type: string;
          status: string;
          rating?: number;
          year?: number;
          notes?: string;
          coverImageUrl?: string;
          progressTotal?: number;
          json?: boolean;
        }) => {
          const { client } = await buildContext(deps);
          const entry = await client.createEntry({
            title: options.title,
            type: oneOf(options.type, ENTRY_TYPES, "--type"),
            status: oneOf(
              options.status,
              ENTRY_STATUSES,
              "--status",
            ) as EntryStatus,
            rating: options.rating,
            year: options.year,
            notes: options.notes,
            cover_image_url: options.coverImageUrl,
            progress_total: options.progressTotal,
          });
          printResult(deps, entry, options.json === true, humanEntry);
        },
      ),
    );

  entries
    .command("update")
    .description(
      "Actualiza campos de una entrada (los --clear-* ponen el campo a null)",
    )
    .argument("<id>", "UUID de la entrada")
    .option("--title <title>")
    .option("--type <type>", `tipo: ${ENTRY_TYPES.join(", ")}`)
    .option("--status <status>", `estado: ${ENTRY_STATUSES.join(", ")}`)
    .option("--rating <n>", "valoración de 1 a 10", floatOption("--rating"))
    .option("--year <n>", "año", integerOption("--year"))
    .option("--notes <text>")
    .option("--cover-image <url>")
    .option(
      "--progress-total <n>",
      "total de progreso",
      floatOption("--progress-total"),
    )
    .option(
      "--current-progress <n>",
      "progreso actual",
      floatOption("--current-progress"),
    )
    .option("--clear-rating", "quita la valoración")
    .option("--clear-year", "quita el año")
    .option("--clear-notes", "quita las notas")
    .option("--clear-cover", "quita la portada")
    .option("--json", "salida JSON")
    .action(
      guard(
        deps,
        async (
          id: string,
          options: {
            title?: string;
            type?: string;
            status?: string;
            rating?: number;
            year?: number;
            notes?: string;
            coverImage?: string;
            progressTotal?: number;
            currentProgress?: number;
            clearRating?: boolean;
            clearYear?: boolean;
            clearNotes?: boolean;
            clearCover?: boolean;
            json?: boolean;
          },
        ) => {
          const patch: UpdateEntryInput = {};
          if (options.title !== undefined) patch.title = options.title;
          if (options.type !== undefined)
            patch.type = oneOf(options.type, ENTRY_TYPES, "--type");
          if (options.status !== undefined)
            patch.status = oneOf(options.status, ENTRY_STATUSES, "--status");
          if (options.rating !== undefined) patch.rating = options.rating;
          if (options.year !== undefined) patch.year = options.year;
          if (options.notes !== undefined) patch.notes = options.notes;
          if (options.coverImage !== undefined)
            patch.cover_image = options.coverImage;
          if (options.progressTotal !== undefined)
            patch.progress_total = options.progressTotal;
          if (options.currentProgress !== undefined)
            patch.current_progress = options.currentProgress;
          if (options.clearRating) patch.rating = null;
          if (options.clearYear) patch.year = null;
          if (options.clearNotes) patch.notes = null;
          if (options.clearCover) patch.cover_image = null;
          const { client } = await buildContext(deps);
          const entry = await client.updateEntry(id, patch);
          printResult(deps, entry, options.json === true, humanEntry);
        },
      ),
    );

  entries
    .command("rm")
    .description("Elimina una entrada de tu colección")
    .argument("<id>", "UUID de la entrada")
    .option("--yes", "no pedir confirmación")
    .action(
      guard(deps, async (id: string, options: { yes?: boolean }) => {
        const { client } = await buildContext(deps);
        const entry = await client.getEntry(id);
        if (options.yes !== true) {
          const ask = deps.confirm ?? askConfirm;
          const ok = await ask(
            `¿Eliminar "${entry.title}" (${entry.id}) de forma permanente?`,
          );
          if (!ok) {
            deps.out("Cancelado.");
            return;
          }
        }
        await client.deleteEntry(id);
        deps.out(`Entrada "${entry.title}" eliminada.`);
      }),
    );

  program
    .command("progress")
    .description(
      "Registra progreso en una entrada (episodios, capítulos, horas o visionados)",
    )
    .argument("<id>", "UUID de la entrada")
    .argument(
      "<new_value>",
      "nuevo valor de progreso",
      floatOption("<new_value>"),
    )
    .option("--note <text>", "nota para el historial de progreso")
    .option(
      "--complete",
      "marca la entrada como completada si alcanza el total",
    )
    .option("--json", "salida JSON")
    .action(
      guard(
        deps,
        async (
          id: string,
          newValue: number,
          options: { note?: string; complete?: boolean; json?: boolean },
        ) => {
          const { client } = await buildContext(deps);
          const entry = await client.updateProgress(id, {
            new_value: newValue,
            note: options.note,
            mark_completed: options.complete ?? false,
          });
          printResult(deps, entry, options.json === true, humanEntry);
        },
      ),
    );
}
