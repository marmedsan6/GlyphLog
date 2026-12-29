import { useFormContext, useWatch } from 'react-hook-form'
import { Input } from '@/components/ui/input'
import { bgOpacity } from '@/lib/tailwind-opacity'
import { SEASON_OPTIONS } from '@/utils/season-labels'
import { FormControl, FormField, FormItem, FormLabel, FormMessage } from '@/components/ui/form'
import {
  ENTRY_NOTES_MAX_LENGTH,
  MAX_RATING,
  MAX_YEAR,
  MIN_RATING,
  MIN_YEAR,
  type EntryFormValues,
} from './entry-form-schema'

interface OptionalFieldsProps {
  disabledYear?: boolean
  // «Corregir datos»: sin nota ni notas, que son seguimiento.
  catalogOnly?: boolean
}

export function OptionalFields({ disabledYear = false, catalogOnly = false }: OptionalFieldsProps) {
  const { control } = useFormContext<EntryFormValues>()
  // La temporada solo existe en anime: el selector desaparece con los demás tipos.
  const type = useWatch({ control, name: 'type' })

  return (
    <div className="mt-2 border-t border-border pt-4">
      {!catalogOnly && <p className="mb-3 text-sm text-muted-foreground">Campos opcionales</p>}
      <div className="space-y-4">
        <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
          {!catalogOnly && (
            <FormField
              control={control}
              name="rating"
              render={({ field }) => (
                <FormItem>
                  <FormLabel>
                    Puntuación ({MIN_RATING} - {MAX_RATING})
                  </FormLabel>
                  <FormControl>
                    <Input
                      type="number"
                      step="0.1"
                      min={MIN_RATING}
                      max={MAX_RATING}
                      placeholder="Ej: 8.5"
                      {...field}
                      value={field.value ?? ''}
                    />
                  </FormControl>
                  <FormMessage />
                </FormItem>
              )}
            />
          )}

          <FormField
            control={control}
            name="year"
            render={({ field }) => (
              <FormItem>
                <FormLabel>Año</FormLabel>
                <FormControl>
                  <Input
                    type="number"
                    min={MIN_YEAR}
                    max={MAX_YEAR}
                    placeholder="Ej: 2024"
                    readOnly={disabledYear}
                    className={
                      disabledYear ? `${bgOpacity.muted[0.5]} cursor-not-allowed opacity-80` : ''
                    }
                    {...field}
                    value={field.value ?? ''}
                  />
                </FormControl>
                <FormMessage />
              </FormItem>
            )}
          />

          {type === 'anime' && (
            <FormField
              control={control}
              name="season"
              render={({ field }) => (
                <FormItem>
                  <FormLabel>Temporada</FormLabel>
                  <FormControl>
                    <select
                      className="w-full rounded-md border border-input bg-background px-3 py-2"
                      {...field}
                      value={field.value ?? ''}
                    >
                      <option value="">Sin temporada</option>
                      {SEASON_OPTIONS.map((option) => (
                        <option key={option.value} value={option.value}>
                          {option.label}
                        </option>
                      ))}
                    </select>
                  </FormControl>
                  <FormMessage />
                </FormItem>
              )}
            />
          )}
        </div>

        {!catalogOnly && (
          <FormField
            control={control}
            name="notes"
            render={({ field }) => (
              <FormItem>
                <div className="flex justify-between">
                  <FormLabel>Notas</FormLabel>
                  <span className="text-xs text-muted-foreground">
                    {field.value?.length ?? 0}/{ENTRY_NOTES_MAX_LENGTH}
                  </span>
                </div>
                <FormControl>
                  <textarea
                    id={field.name}
                    rows={4}
                    maxLength={ENTRY_NOTES_MAX_LENGTH}
                    placeholder="Tus notas sobre esta entrada..."
                    className="w-full resize-y rounded-md border border-input bg-background px-3 py-2 text-base md:text-sm"
                    {...field}
                    value={field.value ?? ''}
                  />
                </FormControl>
                <FormMessage />
              </FormItem>
            )}
          />
        )}
      </div>
    </div>
  )
}
