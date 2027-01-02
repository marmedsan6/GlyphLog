import { Link } from 'react-router-dom'
import { LegalContact, LegalPage, LegalSection } from '@/components/shared/legal-page'
import { getSupportProviders } from '@/lib/support'

const LINK = 'text-foreground underline hover:no-underline'

export function TermsPage() {
  return (
    <LegalPage title="Condiciones de uso" updated="2 de enero de 2027">
      <p>
        Al crear una cuenta en GlyphLog aceptas estas condiciones. Se aplican a la web, a la
        extensión GlyphLog Companion y al acceso desde asistentes o la línea de comandos.
      </p>

      <LegalSection title="Qué es GlyphLog">
        <p>
          Un registro personal de anime, manga, videojuegos, series y películas. Es gratuito y lo
          mantiene una sola persona, como proyecto personal. No aloja ni ofrece las obras.
        </p>
        {getSupportProviders().length > 0 && (
          <p>Donar es voluntario y no da derecho a funciones ni a soporte adicionales.</p>
        )}
      </LegalSection>

      <LegalSection title="Tu cuenta">
        <ul>
          <li>Debes tener al menos 14 años.</li>
          <li>
            Guarda bien tu contraseña. Si la olvidas, te enviamos un enlace para cambiarla al correo
            de tu cuenta, así que usa uno que puedas abrir.
          </li>
          <li>
            Si crees que alguien ha entrado en tu cuenta, cambia la contraseña y revoca los
            dispositivos que no reconozcas.
          </li>
          <li>Puedes borrar la cuenta cuando quieras en Perfil → Tus datos.</li>
        </ul>
      </LegalSection>

      <LegalSection title="Uso permitido">
        <p>Usa GlyphLog para llevar tu propia biblioteca. No está permitido:</p>
        <ul>
          <li>Entrar en cuentas ajenas o intentar saltarse la seguridad o los límites.</li>
          <li>Sobrecargar el servicio o extraer sus datos de forma masiva.</li>
          <li>Subir contenido ilegal o que vulnere los derechos de otras personas.</li>
        </ul>
        <p>
          Si alguien incumple estas reglas, podemos retirar el contenido o cerrar la cuenta. Salvo
          urgencia o impedimento legal, avisaremos antes por correo y podrás responder.
        </p>
      </LegalSection>

      <LegalSection title="Comunidad">
        <p>
          La comunidad sirve para compartir lo que ves: comentarios en las fichas, publicaciones en
          el foro, respuestas, votos y solicitudes de amistad. No se permite insultar, acosar, hacer
          publicidad ni destripar la historia sin taparla.
        </p>
        <p>
          Las{' '}
          <Link to="/community/rules" className={LINK}>
            normas de la comunidad
          </Link>{' '}
          forman parte de estas condiciones. Al usar la comunidad, las aceptas igual que el resto de
          esta página.
        </p>
        <p>
          Podemos borrar un comentario o una publicación y suspender la participación de una cuenta.
          Una cuenta suspendida deja de publicar, responder, votar, comentar y enviar solicitudes, y
          lo que escribió deja de verse. Conserva su colección. Si crees que nos hemos equivocado,
          escríbenos desde el correo de tu cuenta.
        </p>
      </LegalSection>

      <LegalSection title="Tu contenido">
        <p>
          Lo que escribes y subes sigue siendo tuyo. Nos permites guardarlo, copiarlo y mostrarlo
          solo para que GlyphLog funcione. Las imágenes que subes se pueden ver sin iniciar sesión si
          alguien tiene su dirección.
        </p>
        <p>
          Los comentarios se ven de otra forma: cualquiera con cuenta que tenga esa obra en su
          colección lee el comentario con tu nombre de usuario y tu foto.
        </p>
        <p>
          Una publicación del foro la ve cualquiera con cuenta. Aparece con tu nombre de usuario, tu
          foto y la obra que enlaces, si enlazas alguna. Sus respuestas se ven en la misma página.
        </p>
        <p>
          Puedes borrar lo que escribes cuando quieras, también si tu cuenta está suspendida. Borrar
          una publicación borra también sus respuestas. Borrar tu cuenta borra lo que escribiste.
        </p>
      </LegalSection>

      <LegalSection title="GlyphAI y servicios de terceros">
        <ul>
          <li>
            GlyphAI puede equivocarse. Revisa lo que propone antes de guardarlo. Tiene límites de uso
            y puede pausarse para controlar el gasto.
          </li>
          <li>
            Los datos y las imágenes de las obras vienen de catálogos como AniList, IGDB y Trakt.
            Pertenecen a sus titulares y pueden contener errores.
          </li>
          <li>
            Los servicios que conectes, como Simkl o tu asistente de IA, tienen sus propias
            condiciones.
          </li>
        </ul>
      </LegalSection>

      <LegalSection title="Disponibilidad y responsabilidad">
        <p>
          Cuidamos el servicio y hacemos copias de seguridad, pero no podemos garantizar que funcione
          siempre ni que nunca se pierda un dato. Descarga tus datos de vez en cuando. GlyphLog puede
          cambiar o cerrar; si cierra, lo anunciaremos en la web con tiempo para descargarlos, siempre
          que sea posible.
        </p>
        <p>
          En la medida en que la ley lo permita, no respondemos de los daños causados por
          interrupciones, errores de los catálogos o servicios de terceros. Nada de esto limita los
          derechos que la ley te da como consumidor ni la responsabilidad que no se puede excluir.
        </p>
      </LegalSection>

      <LegalSection title="Privacidad, cambios y contacto">
        <p>
          La{' '}
          <Link to="/privacy" className={LINK}>
            política de privacidad
          </Link>{' '}
          explica cómo tratamos tus datos. Si cambiamos estas condiciones, publicaremos aquí la nueva
          versión con su fecha. Si no estás de acuerdo, puedes dejar de usar GlyphLog y borrar tu
          cuenta.
        </p>
        <p>
          Se aplica la ley española, sin quitarte la protección ni los tribunales que te correspondan
          como consumidor. Para cualquier duda, escribe a <LegalContact />.
        </p>
      </LegalSection>
    </LegalPage>
  )
}
