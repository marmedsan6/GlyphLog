import { useState } from 'react'
import { Loader2 } from 'lucide-react'
import { Link } from 'react-router-dom'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import { useImportFromSimkl, useSimklPreview } from '@/hooks/useSimkl'
import type { SimklConflict, SimklPreview, SimklState } from '@/services/simkl.service'
import { getSaveErrorMessage } from '@/utils/api-errors'
import { TYPE_LABELS, getStatusLabel } from '@/utils/entry-labels'

export function SimklImport({ lastImportAt }: { lastImportAt: string | null }) {
  const preview = useSimklPreview()
  const importList = useImportFromSimkl()
  const result = importList.data
  const remaining = preview.data?.remaining ?? 0
  const error = importList.error ?? preview.error

  function handlePreview() {
    importList.reset()
    preview.mutate()
  }

  return (
    <Card>
      <CardHeader>
        <CardTitle role="heading" aria-level={2}>
          Traer mi lista
        </CardTitle>
        <CardDescription>
          Primero ves qué se va a añadir. No se guarda nada hasta que lo confirmes.
          {lastImportAt &&
            ` La última vez fue el ${new Date(lastImportAt).toLocaleDateString('es-ES', { dateStyle: 'long' })}.`}
        </CardDescription>
      </CardHeader>
      <CardContent className="space-y-4 text-sm">
        {preview.data && !result ? (
          <Review
            preview={preview.data}
            isSaving={importList.isPending}
            onConfirm={(useSimkl) => importList.mutate(useSimkl)}
            onCancel={preview.reset}
          />
        ) : (
          <>
            {result && (
              <div role="status" className="space-y-1 rounded-md border bg-muted/40 p-4">
                <p className="font-medium">
                  {result.created + result.updated === 0
                    ? 'Tu biblioteca se queda como estaba.'
                    : 'Lista traída.'}
                </p>
                <p className="text-muted-foreground">
                  {plural(result.created, 'título añadido', 'títulos añadidos')} ·{' '}
                  {plural(result.updated, 'cambiado con lo de Simkl', 'cambiados con lo de Simkl')}
                </p>
                <Remaining count={remaining} />
                <Link to="/collection" className="text-primary underline-offset-4 hover:underline">
                  Ver mi biblioteca
                </Link>
              </div>
            )}
            <Button
              variant={result ? 'outline' : 'default'}
              onClick={handlePreview}
              disabled={preview.isPending}
            >
              {preview.isPending && <Loader2 className="mr-2 h-4 w-4 animate-spin" />}
              {preview.isPending
                ? 'Leyendo tu lista…'
                : lastImportAt
                  ? 'Buscar novedades en Simkl'
                  : 'Ver mi lista de Simkl'}
            </Button>
            {preview.isPending && (
              <p className="text-muted-foreground">
                Con muchas series y películas puede tardar medio minuto.
              </p>
            )}
          </>
        )}
        {error && (
          <p role="alert" className="text-destructive">
            {getSaveErrorMessage(error)}
          </p>
        )}
      </CardContent>
    </Card>
  )
}

interface ReviewProps {
  preview: SimklPreview
  isSaving: boolean
  onConfirm: (useSimkl: string[]) => void
  onCancel: () => void
}

function Review({ preview, isSaving, onConfirm, onCancel }: ReviewProps) {
  const { created, conflicts, unchanged, skipped, remaining } = preview
  // Solo se guardan los choques en los que gana Simkl: por defecto manda GlyphLog.
  const [useSimkl, setUseSimkl] = useState<ReadonlySet<string>>(new Set())

  function choose(id: string, simklWins: boolean) {
    setUseSimkl((previous) => {
      const next = new Set(previous)
      if (simklWins) next.add(id)
      else next.delete(id)
      return next
    })
  }

  if (created.length === 0 && conflicts.length === 0) {
    return (
      <div role="status" className="space-y-3">
        <p>
          {remaining > 0
            ? 'De momento no hay nada nuevo que traer.'
            : unchanged > 0
              ? 'Todo lo que hay en Simkl ya está igual en GlyphLog.'
              : 'No hay nada nuevo que traer de Simkl.'}
        </p>
        <Remaining count={remaining} />
        <Skipped items={skipped} />
        <Button variant="outline" onClick={onCancel}>
          Cerrar
        </Button>
      </div>
    )
  }

  return (
    <div className="space-y-5">
      <dl className="grid grid-cols-3 gap-3">
        <Count label="Nuevos" value={created.length} />
        <Count label="Chocan" value={conflicts.length} />
        <Count label="Iguales" value={unchanged} />
      </dl>
      <Remaining count={remaining} />

      {conflicts.length > 0 && (
        <section aria-labelledby="simkl-conflicts" className="space-y-3">
          <div>
            <h3 id="simkl-conflicts" className="font-semibold">
              Con qué te quedas
            </h3>
            <p className="text-muted-foreground">
              Estos títulos están en los dos sitios con datos distintos. Si no eliges, manda
              GlyphLog.
            </p>
          </div>
          {conflicts.length > 1 && (
            <div className="flex flex-wrap gap-2">
              <Button
                variant="outline"
                size="sm"
                onClick={() => setUseSimkl(new Set())}
                disabled={isSaving}
              >
                GlyphLog en todos
              </Button>
              <Button
                variant="outline"
                size="sm"
                onClick={() => setUseSimkl(new Set(conflicts.map((item) => item.entry_id)))}
                disabled={isSaving}
              >
                Simkl en todos
              </Button>
            </div>
          )}
          <div className="max-h-[28rem] divide-y overflow-y-auto rounded-md border">
            {conflicts.map((conflict) => (
              <Conflict
                key={conflict.entry_id}
                conflict={conflict}
                simklWins={useSimkl.has(conflict.entry_id)}
                disabled={isSaving}
                onChoose={(simklWins) => choose(conflict.entry_id, simklWins)}
              />
            ))}
          </div>
        </section>
      )}

      {created.length > 0 && (
        <details>
          <summary className="cursor-pointer font-medium">
            Ver {plural(created.length, 'título que se añade', 'títulos que se añaden')}
          </summary>
          <ul className="mt-2 max-h-80 divide-y overflow-y-auto rounded-md border">
            {created.map((item) => (
              <li key={`${item.type}-${item.external_id}`} className="px-3 py-2">
                <p className="font-medium">
                  {item.title}
                  {item.year && (
                    <span className="font-normal text-muted-foreground"> ({item.year})</span>
                  )}
                </p>
                <p className="text-muted-foreground">
                  {TYPE_LABELS[item.type]} · {describe(item.type, item.state)}
                </p>
              </li>
            ))}
          </ul>
        </details>
      )}

      <Skipped items={skipped} />

      <div className="flex flex-wrap gap-2">
        <Button onClick={() => onConfirm([...useSimkl])} disabled={isSaving}>
          {isSaving && <Loader2 className="mr-2 h-4 w-4 animate-spin" />}
          {confirmLabel(created.length, useSimkl.size)}
        </Button>
        <Button variant="outline" onClick={onCancel} disabled={isSaving}>
          Cancelar
        </Button>
      </div>
    </div>
  )
}

function Conflict({
  conflict,
  simklWins,
  disabled,
  onChoose,
}: {
  conflict: SimklConflict
  simklWins: boolean
  disabled: boolean
  onChoose: (simklWins: boolean) => void
}) {
  const options = [
    { label: 'GlyphLog', state: conflict.glyphlog, wins: false },
    { label: 'Simkl', state: conflict.simkl, wins: true },
  ]

  return (
    <fieldset className="p-3" disabled={disabled}>
      <legend className="float-left w-full font-medium">{conflict.title}</legend>
      <p className="clear-both mb-2 text-muted-foreground">{TYPE_LABELS[conflict.type]}</p>
      <div className="grid gap-2 sm:grid-cols-2">
        {options.map(({ label, state, wins }) => (
          <label
            key={label}
            className="flex cursor-pointer items-start gap-2 rounded-[4px] border-2 border-border p-2 has-[:checked]:border-primary has-[:focus-visible]:ring-2 has-[:focus-visible]:ring-ring"
          >
            <input
              type="radio"
              name={`simkl-${conflict.entry_id}`}
              checked={simklWins === wins}
              onChange={() => onChoose(wins)}
              className="mt-1 accent-primary"
            />
            <span>
              <span className="block font-medium">{label}</span>
              <span className="block text-muted-foreground">{describe(conflict.type, state)}</span>
            </span>
          </label>
        ))}
      </div>
    </fieldset>
  )
}

function Count({ label, value }: { label: string; value: number }) {
  return (
    <div className="flex flex-col-reverse rounded-md border p-3">
      <dt className="text-muted-foreground">{label}</dt>
      <dd className="font-display text-2xl font-extrabold">{value}</dd>
    </div>
  )
}

function Skipped({ items }: { items: SimklPreview['skipped'] }) {
  if (items.length === 0) return null
  return (
    <details>
      <summary className="cursor-pointer font-medium">
        {plural(items.length, 'título no se puede traer', 'títulos no se pueden traer')}
      </summary>
      <ul className="mt-2 max-h-60 space-y-1 overflow-y-auto">
        {items.map((item, index) => (
          <li key={index}>
            {item.title} <span className="text-muted-foreground">— {item.reason}</span>
          </li>
        ))}
      </ul>
    </details>
  )
}

function Remaining({ count }: { count: number }) {
  if (count === 0) return null
  return (
    <p className="rounded-md border p-4">
      {count === 1
        ? 'Queda 1 serie o película por buscar en el catálogo.'
        : `Quedan ${count.toLocaleString('es-ES')} series y películas por buscar en el catálogo.`}{' '}
      Van por partes: cuando acabes con esto, espera unos minutos y vuelve a pedir la lista.
    </p>
  )
}

function describe(type: SimklConflict['type'], state: SimklState): string {
  return [
    getStatusLabel(type, state.status),
    // Una película se ve o no se ve: su estado ya lo dice.
    ...(type === 'movie' ? [] : [plural(state.progress ?? 0, 'episodio', 'episodios')]),
    state.rating == null ? 'sin nota' : `nota ${state.rating.toLocaleString('es-ES')}`,
  ].join(' · ')
}

function confirmLabel(created: number, updated: number): string {
  if (created > 0 && updated > 0) return `Añadir ${created} y cambiar ${updated}`
  if (created > 0) return `Añadir ${plural(created, 'título', 'títulos')}`
  if (updated > 0) return `Cambiar ${plural(updated, 'título', 'títulos')}`
  return 'Dejar GlyphLog como está'
}

function plural(count: number, one: string, many: string): string {
  return `${count.toLocaleString('es-ES')} ${count === 1 ? one : many}`
}
