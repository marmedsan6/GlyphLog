import { Link } from 'react-router-dom'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import { useSimklStatus } from '@/hooks/useSimkl'

// Conectar es opcional: si el servidor no lo ofrece o no responde, el perfil sigue igual.
export function SimklCard() {
  const { data: status } = useSimklStatus()
  if (!status?.available) return null

  return (
    <Card>
      <CardHeader>
        <CardTitle role="heading" aria-level={2}>
          Simkl
        </CardTitle>
        <CardDescription>
          {status.needs_reconnect
            ? 'Simkl ya no acepta el permiso que diste. Vuelve a conectar para seguir sincronizando.'
            : status.connected
              ? 'Tu cuenta está conectada. Trae tu lista o elige si envías allí tus cambios.'
              : 'Si tienes cuenta en Simkl, puedes traer tu lista de anime, series y películas y enviar allí tus cambios. Es opcional.'}
        </CardDescription>
      </CardHeader>
      <CardContent>
        <Button asChild variant="outline">
          <Link to="/profile/simkl">
            {status.connected && !status.needs_reconnect ? 'Gestionar Simkl' : 'Conectar con Simkl'}
          </Link>
        </Button>
      </CardContent>
    </Card>
  )
}
