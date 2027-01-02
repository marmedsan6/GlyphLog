import { useState } from 'react'
import { flushSync } from 'react-dom'
import { useNavigate } from 'react-router-dom'
import { useMutation } from '@tanstack/react-query'
import { Download } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { useToast } from '@/hooks/use-toast'
import { useAuth } from '@/hooks/useAuth'
import { deleteAccount, exportAccount } from '@/services/account.service'
import { getSaveErrorMessage } from '@/utils/api-errors'

const CONFIRMATION = 'BORRAR'

function saveFile(content: Blob): void {
  const url = URL.createObjectURL(content)
  const link = document.createElement('a')
  link.href = url
  link.download = `glyphlog-datos-${new Date().toLocaleDateString('sv-SE')}.json`
  link.click()
  // Safari empieza a leer el archivo después del clic.
  setTimeout(() => URL.revokeObjectURL(url), 10_000)
}

export function AccountDataCard() {
  const { toast } = useToast()
  const [isOpen, setIsOpen] = useState(false)
  const download = useMutation({
    mutationFn: exportAccount,
    onSuccess: saveFile,
    onError: (error) =>
      toast({
        title: 'No se pudieron descargar tus datos',
        description: getSaveErrorMessage(error),
        variant: 'destructive',
      }),
  })

  return (
    <Card>
      <CardHeader>
        <CardTitle role="heading" aria-level={2}>
          Tus datos
        </CardTitle>
        <CardDescription>
          La descarga es un archivo JSON con tu biblioteca, su historial, tus listas y tus
          conversaciones. Las portadas y la foto de perfil no van dentro.
        </CardDescription>
      </CardHeader>
      <CardContent className="flex flex-wrap gap-2">
        <Button
          type="button"
          variant="outline"
          disabled={download.isPending}
          onClick={() => download.mutate()}
        >
          <Download className="mr-2 h-4 w-4" />
          {download.isPending ? 'Preparando…' : 'Descargar mis datos'}
        </Button>
        <Button
          type="button"
          variant="ghost"
          className="text-destructive hover:text-destructive"
          onClick={() => setIsOpen(true)}
        >
          Borrar mi cuenta
        </Button>
      </CardContent>
      <Dialog open={isOpen} onOpenChange={setIsOpen}>
        <DialogContent>
          <DeleteAccountForm onCancel={() => setIsOpen(false)} />
        </DialogContent>
      </Dialog>
    </Card>
  )
}

function DeleteAccountForm({ onCancel }: { onCancel: () => void }) {
  const navigate = useNavigate()
  const { logout } = useAuth()
  const { toast } = useToast()
  const [typed, setTyped] = useState('')
  const remove = useMutation({
    mutationFn: () => deleteAccount(CONFIRMATION),
    onSuccess: () => {
      // Las dos cosas en el mismo pintado: si la sesión se cierra antes, la ruta
      // protegida manda a /login; si se cierra después, la portada pide datos sin cuenta.
      flushSync(() => {
        navigate('/', { replace: true })
        logout()
      })
      toast({ title: 'Cuenta borrada' })
    },
  })

  function handleSubmit(event: React.FormEvent) {
    event.preventDefault()
    remove.mutate()
  }

  return (
    <form onSubmit={handleSubmit} className="space-y-4">
      <DialogHeader>
        <DialogTitle>¿Borrar tu cuenta?</DialogTitle>
        <DialogDescription>
          Se borran tu biblioteca, el historial, las conversaciones, las imágenes y los dispositivos
          conectados. No se puede deshacer.
        </DialogDescription>
      </DialogHeader>
      <div className="space-y-2">
        <Label htmlFor="delete-confirmation">Escribe {CONFIRMATION} para confirmar</Label>
        <Input
          id="delete-confirmation"
          autoComplete="off"
          autoCapitalize="characters"
          spellCheck={false}
          value={typed}
          onChange={(event) => setTyped(event.target.value)}
        />
      </div>
      {remove.isError && (
        <p role="alert" className="text-sm text-destructive">
          {getSaveErrorMessage(remove.error)}
        </p>
      )}
      <DialogFooter className="gap-2">
        <Button type="button" variant="outline" onClick={onCancel}>
          Cancelar
        </Button>
        <Button
          type="submit"
          variant="destructive"
          disabled={typed.trim() !== CONFIRMATION || remove.isPending}
        >
          {remove.isPending ? 'Borrando…' : 'Borrar cuenta'}
        </Button>
      </DialogFooter>
    </form>
  )
}
