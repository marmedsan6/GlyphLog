import { useState } from 'react'
import { zodResolver } from '@hookform/resolvers/zod'
import { useForm } from 'react-hook-form'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import {
  Form,
  FormControl,
  FormField,
  FormItem,
  FormLabel,
  FormMessage,
} from '@/components/ui/form'
import { Input } from '@/components/ui/input'
import { getCoverImageUrl } from '@/utils/cover-image-url'
import {
  entryFormSchema,
  EntryTypeSelect,
  ImageUploader,
  OptionalFields,
  ProgressConfigSelector,
  validateImageFile,
  type EntryFormValues,
} from '@/components/shared/entry-form'
import type { EntryCorrection, EntryResponse } from '@/types'

export interface EntryCorrectionFormProps {
  entry: EntryResponse
  onSubmit: (changes: EntryCorrection) => Promise<void>
  onCancel: () => void
  isSubmitting: boolean
}

// Solo lo que ha cambiado: lo demás (y todo el seguimiento) no se toca.
function getChanges(
  entry: EntryResponse,
  values: EntryFormValues,
  cover: File | null | undefined
): EntryCorrection {
  const changes: EntryCorrection = {}
  const year = values.year ? parseInt(values.year, 10) : null
  const total = values.progress_total ? parseFloat(values.progress_total) : null
  const typeChanged = values.type !== entry.type

  if (values.title.trim() !== entry.title) changes.title = values.title.trim()
  if (typeChanged) changes.type = values.type
  if (year !== entry.year) changes.year = year
  if (
    values.type !== 'movie' &&
    !(values.type === 'series' && entry.type === 'series' && entry.external_source === 'trakt') &&
    (typeChanged || total !== entry.progress_total)
  )
    changes.progress_total = total
  // La API rechaza una temporada en manga o juegos y la borra al cambiar de tipo.
  const season = values.season || null
  if (values.type === 'anime' && season !== entry.season) changes.season = season
  if (cover !== undefined) changes.cover_image = cover
  return changes
}

export function EntryCorrectionForm({
  entry,
  onSubmit,
  onCancel,
  isSubmitting,
}: EntryCorrectionFormProps) {
  const [keepCoverImage, setKeepCoverImage] = useState(true)
  const [selectedImage, setSelectedImage] = useState<File | null>(null)
  const [imageError, setImageError] = useState<string | null>(null)
  // Los valores de partida no se recalculan: un guardado de fondo no pisa lo escrito.
  const [initial] = useState(entry)

  const form = useForm<EntryFormValues>({
    resolver: zodResolver(entryFormSchema),
    defaultValues: {
      title: initial.title,
      type: initial.type,
      status: initial.status,
      year: initial.year?.toString() ?? '',
      progress_total: initial.progress_total?.toString() ?? '',
      season: initial.season ?? '',
    },
  })

  function handleImageChange(file: File | null) {
    const validationError = validateImageFile(file)
    setImageError(validationError)
    setSelectedImage(validationError ? null : file)
  }

  function handleRemoveImage() {
    setKeepCoverImage(false)
    setSelectedImage(null)
    setImageError(null)
  }

  function handleCancel(): void {
    if (form.formState.isDirty || selectedImage !== null || !keepCoverImage) {
      if (!window.confirm('Tienes cambios sin guardar. ¿Seguro que quieres cancelar?')) return
    }
    onCancel()
  }

  async function handleSubmitForm(values: EntryFormValues) {
    const validationError = validateImageFile(selectedImage)
    if (validationError) {
      setImageError(validationError)
      return
    }
    const cover = selectedImage ?? (keepCoverImage ? undefined : null)
    await onSubmit(getChanges(initial, values, cover))
  }

  return (
    <Card>
      <CardHeader>
        <CardTitle>Corregir datos</CardTitle>
      </CardHeader>
      <CardContent>
        <Form {...form}>
          <form onSubmit={form.handleSubmit(handleSubmitForm)} className="space-y-4">
            <FormField
              control={form.control}
              name="title"
              render={({ field }) => (
                <FormItem>
                  <FormLabel>Título</FormLabel>
                  <FormControl>
                    <Input {...field} />
                  </FormControl>
                  <FormMessage />
                </FormItem>
              )}
            />
            <EntryTypeSelect />
            <ProgressConfigSelector
              linked={entry.type === 'series' && entry.external_source === 'trakt'}
            />
            <OptionalFields catalogOnly />
            <ImageUploader
              currentImageUrl={keepCoverImage ? getCoverImageUrl(entry.cover_image) : null}
              selectedImage={selectedImage}
              onChange={handleImageChange}
              onRemove={handleRemoveImage}
              error={imageError}
              allowChange
            />
            {!keepCoverImage && selectedImage === null && (
              <p className="text-sm text-muted-foreground">
                La imagen actual se eliminará al guardar.
              </p>
            )}
            <div className="flex gap-2">
              <Button type="submit" className="h-11 flex-1" disabled={isSubmitting}>
                {isSubmitting ? 'Guardando...' : 'Guardar cambios'}
              </Button>
              <Button
                type="button"
                variant="outline"
                className="h-11"
                onClick={handleCancel}
                disabled={isSubmitting}
              >
                Cancelar
              </Button>
            </div>
          </form>
        </Form>
      </CardContent>
    </Card>
  )
}
