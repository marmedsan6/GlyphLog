/**
 * Página de importación inteligente de listas con Claude.
 * Wizard de 3 pasos: seleccionar fuente, pegar contenido, preview y confirmar.
 */

import { useState } from 'react'
import type { ChangeEvent } from 'react'
import { useNavigate } from 'react-router-dom'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import { Textarea } from '@/components/ui/textarea'
import { Label } from '@/components/ui/label'
import { useParseImport } from '@/hooks/useParseImport'
import { useExecuteImport } from '@/hooks/useExecuteImport'
import { useToast } from '@/hooks/use-toast'
import { GlyphAiError } from '@/components/shared/glyphai-error'
import { getApiErrorMessage, isGlyphAiPaused } from '@/utils/api-errors'
import { keepOnlyList, readImportFile } from '@/utils/import-file'
import { ImportPreview } from './import-preview'
import type { ImportSource, ParsedEntry } from '@/services/import.service'
import { ArrowLeft, FileText, Upload } from 'lucide-react'

export function ImportPage() {
  const [step, setStep] = useState<1 | 2 | 3>(1)
  const [source, setSource] = useState<ImportSource>('text')
  const [content, setContent] = useState('')
  const [parsedEntries, setParsedEntries] = useState<ParsedEntry[]>([])
  const [warnings, setWarnings] = useState<string[]>([])

  const { mutate: parse, isPending: isParsing } = useParseImport()
  const { mutate: execute, isPending: isExecuting } = useExecuteImport()
  const [fileName, setFileName] = useState<string | null>(null)
  const { toast } = useToast()
  const navigate = useNavigate()

  const sourceOptions: Array<{ value: ImportSource; label: string; description: string }> = [
    { value: 'text', label: 'Texto libre', description: 'Pega tu lista en cualquier formato' },
    { value: 'mal', label: 'MyAnimeList', description: 'Export XML o HTML copiado de la web' },
    { value: 'anilist', label: 'AniList', description: 'Export JSON desde configuración' },
    { value: 'kitsu', label: 'Kitsu', description: 'Export JSON' },
    { value: 'steam', label: 'Steam', description: 'Lista de juegos copiada de la biblioteca' },
  ]

  function handleParse() {
    if (content.trim().length < 10) {
      toast({
        variant: 'destructive',
        title: 'Contenido insuficiente',
        description: 'Pega al menos 10 caracteres de tu lista o sube un archivo',
      })
      return
    }

    let list: string
    try {
      list = keepOnlyList(content)
    } catch (error) {
      toast({
        variant: 'destructive',
        title: 'No se pudo leer la lista',
        description: error instanceof Error ? error.message : 'Error inesperado al leer la lista',
      })
      return
    }

    parse(
      { source, content: list },
      {
        onSuccess: (data) => {
          setParsedEntries(data.entries)
          setWarnings(data.warnings)
          setStep(3)
          toast({
            title: 'Lista parseada',
            description: `Se encontraron ${data.entries.length} entradas`,
          })
        },
        onError: (error) => {
          toast({
            variant: 'destructive',
            title: 'Error al parsear',
            description: (
              <GlyphAiError message={getApiErrorMessage(error)} paused={isGlyphAiPaused(error)} />
            ),
          })
        },
      }
    )
  }

  async function handleFileChange(event: ChangeEvent<HTMLInputElement>): Promise<void> {
    const file = event.target.files?.[0]
    event.target.value = '' // permite re-subir el mismo archivo
    if (!file) return

    try {
      const text = await readImportFile(file)
      setContent(text)
      setFileName(file.name)
      toast({
        title: 'Archivo cargado',
        description: `"${file.name}" (${(text.length / 1000).toFixed(0)}k caracteres) listo para parsear`,
      })
    } catch (error) {
      toast({
        variant: 'destructive',
        title: 'No se pudo leer el archivo',
        description: error instanceof Error ? error.message : 'Error inesperado al leer el archivo',
      })
    }
  }

  function handleExecuteImport(entries: ParsedEntry[]) {
    execute(
      { entries },
      {
        onSuccess: (data) => {
          toast({
            title: 'Importación completada',
            // Con la colección llena fallan todas por lo mismo: sin el motivo, solo se ven números.
            description: [
              `${data.created} creadas, ${data.skipped} omitidas, ${data.errors.length} errores`,
              data.errors[0]?.error,
            ]
              .filter(Boolean)
              .join('. '),
          })
          navigate('/collection')
        },
        onError: (error) => {
          toast({
            variant: 'destructive',
            title: 'Error al importar',
            description: getApiErrorMessage(error),
          })
        },
      }
    )
  }

  return (
    <div className="container max-w-4xl py-8">
      <div className="mb-6">
        <Button variant="ghost" onClick={() => navigate('/collection')} className="mb-4">
          <ArrowLeft className="mr-2 h-4 w-4" />
          Volver a la colección
        </Button>
        <p className="text-[11px] text-primary">
          Migración
        </p>
        <h1 className="mt-1 font-display text-3xl font-extrabold tracking-tight">
          Importar lista
        </h1>
        <p className="text-muted-foreground mt-2">
          Importa tu colección desde MyAnimeList, AniList, Steam o cualquier lista de texto
        </p>
      </div>
      <div className="rule-double mb-6" />

      {/* Step 1: Seleccionar fuente */}
      {step === 1 && (
        <Card>
          <CardHeader>
            <CardTitle>Paso 1: Selecciona la fuente</CardTitle>
            <CardDescription>¿De dónde proviene tu lista?</CardDescription>
          </CardHeader>
          <CardContent className="space-y-4">
            <div className="grid gap-4">
              {sourceOptions.map((option) => (
                <Card
                  key={option.value}
                  className={`cursor-pointer transition-colors hover:bg-accent ${
                    source === option.value ? 'border-primary bg-accent' : ''
                  }`}
                  onClick={() => setSource(option.value)}
                >
                  <CardHeader>
                    <CardTitle className="text-base">{option.label}</CardTitle>
                    <CardDescription>{option.description}</CardDescription>
                  </CardHeader>
                </Card>
              ))}
            </div>
            <Button onClick={() => setStep(2)} className="w-full">
              Continuar
            </Button>
          </CardContent>
        </Card>
      )}

      {/* Step 2: Pegar contenido */}
      {step === 2 && (
        <Card>
          <CardHeader>
            <CardTitle>Paso 2: Pega tu lista</CardTitle>
            <CardDescription>
              Claude analizará el contenido y extraerá las entradas automáticamente
            </CardDescription>
          </CardHeader>
          <CardContent className="space-y-4">
            <div className="space-y-2">
              <Label htmlFor="import-file">O sube tu export de MyAnimeList (.xml o .xml.gz)</Label>
              <div className="flex items-center gap-2">
                <Button variant="outline" size="sm" onClick={() => document.getElementById('import-file')?.click()}>
                  <Upload className="mr-2 h-4 w-4" />
                  Elegir archivo
                </Button>
                <input
                  id="import-file"
                  type="file"
                  accept=".xml,.json,.txt,.gz"
                  className="hidden"
                  onChange={(e) => {
                    void handleFileChange(e)
                  }}
                />
                {fileName && (
                  <span className="text-xs text-muted-foreground" data-testid="import-file-name">
                    {fileName}
                  </span>
                )}
              </div>
              <p className="text-xs text-muted-foreground">
                Formatos: .xml (MAL/AniList/Kitsu), .json (AniList/Steam), .txt. Los .gz se
                descomprimen en tu navegador.
              </p>
            </div>
            <div className="space-y-2">
              <Label htmlFor="content">O pega el contenido directamente</Label>
              <Textarea
                id="content"
                placeholder="Pega aquí tu lista…"
                value={content}
                onChange={(e) => setContent(e.target.value)}
                rows={15}
                className="font-mono text-sm"
              />
              <p className="text-xs text-muted-foreground">
                💡 Esto usa Claude/Bedrock y consume aproximadamente 5-15k tokens por cada 100 entradas
              </p>
            </div>
            <div className="flex gap-2">
              <Button variant="outline" onClick={() => setStep(1)}>
                Atrás
              </Button>
              <Button onClick={handleParse} disabled={isParsing} className="flex-1">
                {isParsing ? (
                  <>Analizando... (puede tardar 10-30 segundos)</>
                ) : (
                  <>
                    <FileText className="mr-2 h-4 w-4" />
                    Parsear lista
                  </>
                )}
              </Button>
            </div>
          </CardContent>
        </Card>
      )}

      {/* Step 3: Preview y confirmación */}
      {step === 3 && (
        <ImportPreview
          entries={parsedEntries}
          warnings={warnings}
          onImport={handleExecuteImport}
          onBack={() => setStep(2)}
          isImporting={isExecuting}
        />
      )}
    </div>
  )
}
