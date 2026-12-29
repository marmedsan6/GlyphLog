import { useId, useState } from 'react'
import { Check, Copy } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Checkbox } from '@/components/ui/checkbox'
import { Label } from '@/components/ui/label'

interface RecoveryCodeProps {
  code: string
  doneLabel: string
  onDone: () => void
}

/**
 * Enseña el código de recuperación, que no se puede volver a consultar. Por eso no
 * deja seguir hasta marcar que está guardado.
 */
export function RecoveryCode({ code, doneLabel, onDone }: RecoveryCodeProps) {
  const checkboxId = useId()
  const [saved, setSaved] = useState(false)
  const [copy, setCopy] = useState<'idle' | 'copied' | 'error'>('idle')

  async function handleCopy(): Promise<void> {
    try {
      await navigator.clipboard.writeText(code)
      setCopy('copied')
    } catch {
      setCopy('error')
    }
  }

  return (
    <div className="space-y-4">
      <p className="text-sm text-muted-foreground">
        Es la única forma de entrar si olvidas la contraseña. Guárdalo en un gestor de contraseñas o
        en papel: no lo volveremos a enseñar y, si pierdes las dos cosas, nadie puede recuperar tu
        cuenta.
      </p>
      <p
        data-testid="recovery-code"
        className="rounded-md border border-border bg-muted px-3 py-4 text-center font-mono text-lg tracking-wide text-foreground"
      >
        {/* Los grupos no se parten al cambiar de línea. */}
        {code.split('-').map((group, index) => (
          <span key={index}>
            {index > 0 && '-'}
            <wbr />
            <span className="whitespace-nowrap">{group}</span>
          </span>
        ))}
      </p>
      <Button type="button" variant="outline" className="w-full" onClick={() => void handleCopy()}>
        {copy === 'copied' ? <Check className="mr-2 h-4 w-4" /> : <Copy className="mr-2 h-4 w-4" />}
        {copy === 'copied' ? 'Copiado' : 'Copiar código'}
      </Button>
      {copy === 'error' && (
        <p role="alert" className="text-xs text-destructive">
          No se pudo copiar. Selecciona el código y cópialo a mano.
        </p>
      )}
      <div className="flex min-h-11 items-center gap-3">
        <Checkbox
          id={checkboxId}
          checked={saved}
          onCheckedChange={(checked) => setSaved(checked === true)}
        />
        <Label htmlFor={checkboxId} className="flex-1 py-3">
          Lo he guardado
        </Label>
      </div>
      <Button type="button" className="w-full" disabled={!saved} onClick={onDone}>
        {doneLabel}
      </Button>
    </div>
  )
}
