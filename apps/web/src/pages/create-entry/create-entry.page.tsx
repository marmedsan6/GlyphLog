import { getCoverImageUrl } from '@/utils/cover-image-url'
import { useState } from 'react'
import { useNavigate } from 'react-router-dom'
import { zodResolver } from '@hookform/resolvers/zod'
import { useForm } from 'react-hook-form'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import { Form } from '@/components/ui/form'
import { useCreateEntry } from '@/hooks/useCreateEntry'
import { getApiErrorMessage } from '@/utils/api-errors'
import {
  EntryFormFields,
  entryFormSchema,
  FIXED_PROGRESS_UNIT,
  ImageUploader,
  validateImageFile,
  ExternalSearchAutocomplete,
  type EntryFormValues,
  type ProgressTotalSource,
  type SelectedExternalRef,
} from '@/components/shared/entry-form'

export function CreateEntryPage() {
  const navigate = useNavigate()
  const { mutateAsync: createEntryAsync, isPending, error: mutationError } = useCreateEntry()
  const [coverImage, setCoverImage] = useState<File | null>(null)
  const [remoteCoverUrl, setRemoteCoverUrl] = useState<string | null>(null)
  const [isAutocompleted, setIsAutocompleted] = useState(false)
  const [progressTotalSource, setProgressTotalSource] = useState<ProgressTotalSource | null>(null)
  const [externalRef, setExternalRef] = useState<SelectedExternalRef | null>(null)
  const [imageError, setImageError] = useState<string | null>(null)
  const [apiError, setApiError] = useState<string | null>(null)

  const form = useForm<EntryFormValues>({
    resolver: zodResolver(entryFormSchema),
    defaultValues: {
      title: '',
      type: 'anime',
      status: 'watching',
      rating: '',
      year: '',
      notes: '',
      progress_total: '',
      season: '',
    },
  })

  function handleImageChange(file: File | null) {
    const error = validateImageFile(file)
    setImageError(error)
    setCoverImage(error ? null : file)
    if (file) {
      setRemoteCoverUrl(null)
    }
  }

  async function onSubmit(values: EntryFormValues) {
    setApiError(null)

    const imageValidationError = validateImageFile(coverImage)
    if (imageValidationError) {
      setImageError(imageValidationError)
      return
    }

    const title = values.title.trim()
    // El id del catálogo solo vale para lo que se eligió: si el usuario cambió
    // después el título o el tipo, ya no describe la misma obra.
    const catalogRef =
      externalRef && externalRef.title.trim() === title && externalRef.type === values.type
        ? externalRef
        : null

    try {
      await createEntryAsync({
        title,
        type: values.type,
        status: values.status,
        rating: values.rating ? parseFloat(values.rating) : null,
        year: values.year ? parseInt(values.year, 10) : null,
        notes: values.notes?.trim() || null,
        progress_unit: FIXED_PROGRESS_UNIT[values.type],
        progress_total:
          values.type !== 'movie' && catalogRef?.source !== 'trakt' && values.progress_total
            ? parseFloat(values.progress_total)
            : null,
        cover_image: coverImage || remoteCoverUrl,
        season: values.type === 'anime' && values.season ? values.season : null,
        external_source: catalogRef?.source ?? null,
        external_id: catalogRef?.id ?? null,
      })
      navigate('/collection')
    } catch (err) {
      setApiError(getApiErrorMessage(err))
    }
  }

  return (
    <div className="flex min-h-screen items-center justify-center py-8">
      <Card className="mx-4 w-full max-w-4xl">
        <CardHeader>
          <p className="text-[10px] text-primary">Catálogo</p>
          <CardTitle className="font-display text-3xl font-extrabold">Nueva entrada</CardTitle>
        </CardHeader>
        <CardContent className="space-y-6">
          <Form {...form}>
            <form onSubmit={form.handleSubmit(onSubmit)} className="space-y-6">
              {(apiError || mutationError) && (
                <div className="rounded-md bg-destructive/10 p-3 text-sm text-destructive">
                  {apiError || mutationError?.message}
                </div>
              )}

              <ExternalSearchAutocomplete
                onSelectCover={(url) => {
                  setRemoteCoverUrl(url)
                  setCoverImage(null)
                }}
                onClearCover={() => {
                  setRemoteCoverUrl(null)
                  setCoverImage(null)
                }}
                isAutocompleted={isAutocompleted}
                setIsAutocompleted={setIsAutocompleted}
                onProgressTotalSource={setProgressTotalSource}
                onSelectExternalRef={setExternalRef}
              />

              <div className="grid grid-cols-1 gap-6 sm:grid-cols-[220px_1fr]">
                <ImageUploader
                  currentImageUrl={getCoverImageUrl(remoteCoverUrl)}
                  selectedImage={coverImage}
                  onChange={handleImageChange}
                  onRemove={() => setRemoteCoverUrl(null)}
                  error={imageError}
                  allowChange={!isAutocompleted}
                  previewVariant="portrait"
                />

                <div className="space-y-4">
                  <EntryFormFields
                    isAutocompleted={isAutocompleted}
                    progressTotalSource={progressTotalSource}
                    onProgressTotalSource={setProgressTotalSource}
                  />

                  <div className="flex gap-2 pt-2">
                    <Button type="submit" variant="ink" className="flex-1" disabled={isPending}>
                      {isPending ? 'Creando...' : 'Crear entrada'}
                    </Button>
                    <Button type="button" variant="outline" onClick={() => navigate('/collection')}>
                      Cancelar
                    </Button>
                  </div>
                </div>
              </div>
            </form>
          </Form>
        </CardContent>
      </Card>
    </div>
  )
}
