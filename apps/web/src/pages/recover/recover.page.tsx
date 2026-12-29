import { useState } from 'react'
import { Link, useNavigate } from 'react-router-dom'
import { RecoveryCode } from '@/components/shared/recovery-code'
import { ThemeToggle } from '@/components/shared/theme-toggle'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardHeader } from '@/components/ui/card'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { recoverAccount } from '@/services/account.service'
import { getSaveErrorMessage } from '@/utils/api-errors'
import { newPasswordError } from '@/utils/new-password'

export function RecoverPage() {
  const navigate = useNavigate()
  const [email, setEmail] = useState('')
  const [code, setCode] = useState('')
  const [password, setPassword] = useState('')
  const [repeated, setRepeated] = useState('')
  const [error, setError] = useState<string | null>(null)
  const [isSending, setIsSending] = useState(false)
  const [newCode, setNewCode] = useState<string | null>(null)

  async function handleSubmit(event: React.FormEvent) {
    event.preventDefault()
    const invalid = newPasswordError(password, repeated)
    setError(invalid)
    if (invalid) return

    setIsSending(true)
    try {
      setNewCode(await recoverAccount({ email, recovery_code: code, new_password: password }))
    } catch (err) {
      setError(getSaveErrorMessage(err))
    } finally {
      setIsSending(false)
    }
  }

  return (
    <main className="flex min-h-screen flex-col bg-background">
      <header className="flex items-center justify-between px-6 py-4 sm:px-10">
        <Link to="/" className="font-display text-2xl font-extrabold leading-none text-foreground">
          GlyphLog
        </Link>
        <ThemeToggle />
      </header>
      <div className="flex flex-1 items-center justify-center px-4 pb-16">
        <Card className="w-full max-w-sm border-border/90 shadow-card">
          <CardHeader className="items-center text-center">
            <h1 className="font-display text-3xl font-extrabold leading-tight tracking-tight">
              {newCode ? 'Tu código nuevo' : 'Recuperar la cuenta'}
            </h1>
            {newCode && (
              <p role="status" className="text-sm text-muted-foreground">
                Contraseña cambiada. El código que has usado ya no vale.
              </p>
            )}
          </CardHeader>
          <CardContent>
            {newCode ? (
              <RecoveryCode
                code={newCode}
                doneLabel="Ir a iniciar sesión"
                onDone={() => navigate('/login', { replace: true })}
              />
            ) : (
              <form onSubmit={handleSubmit} className="space-y-4">
                {error && (
                  <div
                    role="alert"
                    className="rounded-md bg-destructive/10 p-3 text-sm text-destructive"
                  >
                    {error}
                  </div>
                )}
                <div className="space-y-2">
                  <Label htmlFor="email">Email</Label>
                  <Input
                    id="email"
                    type="email"
                    autoComplete="username"
                    value={email}
                    onChange={(e) => setEmail(e.target.value)}
                    required
                  />
                </div>
                <div className="space-y-2">
                  <Label htmlFor="code">Código de recuperación</Label>
                  <Input
                    id="code"
                    className="font-mono"
                    autoComplete="off"
                    autoCapitalize="characters"
                    spellCheck={false}
                    placeholder="XXXX-XXXX-XXXX-…"
                    value={code}
                    onChange={(e) => setCode(e.target.value)}
                    required
                  />
                </div>
                <div className="space-y-2">
                  <Label htmlFor="new-password">Contraseña nueva</Label>
                  <Input
                    id="new-password"
                    type="password"
                    autoComplete="new-password"
                    placeholder="Mínimo 8 caracteres"
                    value={password}
                    onChange={(e) => setPassword(e.target.value)}
                    required
                  />
                </div>
                <div className="space-y-2">
                  <Label htmlFor="repeat-password">Repite la contraseña nueva</Label>
                  <Input
                    id="repeat-password"
                    type="password"
                    autoComplete="new-password"
                    value={repeated}
                    onChange={(e) => setRepeated(e.target.value)}
                    required
                  />
                </div>
                <p className="text-xs text-muted-foreground">
                  Se cerrarán todas tus sesiones y se desconectarán la extensión y los asistentes.
                </p>
                <Button type="submit" className="w-full" disabled={isSending}>
                  {isSending ? 'Cambiando contraseña…' : 'Cambiar contraseña'}
                </Button>
                <p className="text-center text-sm">
                  <Link to="/login" className="text-foreground underline hover:no-underline">
                    Volver a iniciar sesión
                  </Link>
                </p>
              </form>
            )}
          </CardContent>
        </Card>
      </div>
    </main>
  )
}
