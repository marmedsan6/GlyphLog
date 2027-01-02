import { Link } from 'react-router-dom'
import { LegalContact, LegalPage, LegalSection } from '@/components/shared/legal-page'
import { getSupportProviders } from '@/lib/support'

const LINK = 'text-foreground underline hover:no-underline'

// Cada afirmación describe lo que hace el código. Si cambias qué se guarda, a quién se envía
// o cuánto dura, cambia también esta página y su fecha.
export function PrivacyPage() {
  const providers = getSupportProviders()
  return (
    <LegalPage title="Privacidad de GlyphLog" updated="2 de enero de 2027">
      <p>
        Esta página explica qué datos trata GlyphLog en la web, en la extensión GlyphLog Companion y
        cuando conectas un asistente de IA o la línea de comandos. GlyphLog es gratuito, no tiene
        publicidad ni herramientas de analítica y no vende tus datos.
      </p>

      <LegalSection title="Quién es responsable">
        <p>
          La persona que mantiene GlyphLog, un proyecto personal. Para cualquier pregunta o para
          ejercer tus derechos, escribe a <LegalContact />.
        </p>
      </LegalSection>

      <LegalSection title="Qué datos guardamos">
        <ul>
          <li>
            <strong>Cuenta:</strong> tu correo y las fechas de alta y de cambios. La contraseña se
            guarda como hash, no en claro. Si entras con Google, guardamos tu correo y el
            identificador de tu cuenta de Google, no tu nombre ni tu foto.
          </li>
          <li>
            <strong>Perfil:</strong> el nombre de usuario, la biografía y la foto, si los añades, y
            los tipos de obra que has apagado.
          </li>
          <li>
            <strong>Biblioteca:</strong> las obras que registras, con su estado, nota, progreso,
            apuntes y portada, el historial de avances, tus favoritas y tus listas.
          </li>
          <li>
            <strong>Comunidad:</strong> tus comentarios, con lo que llevabas de cada obra al
            escribirlos; tus publicaciones del foro y sus respuestas, con el título, el texto y la
            obra que enlazan; tus votos; tus amigos y las solicitudes; las personas que bloqueas;
            las denuncias que envías, con una copia del texto denunciado, y si la cuenta está
            suspendida.
          </li>
          <li>
            <strong>GlyphAI:</strong> tus conversaciones, qué función usas y cuándo, y el gasto de
            cada llamada al modelo.
          </li>
          <li>
            <strong>Mensajes que nos mandas desde «¿Echas algo en falta?»:</strong> el texto y si
            nos dejas escribirte. Si avisas de un fallo, también la página en la que estabas, el
            navegador, la versión de la web y la captura, si la añades. Solo los lee quien mantiene
            GlyphLog.
          </li>
          <li>
            <strong>Sesiones y dispositivos:</strong> las fechas de uso, el navegador de cada sesión
            y el nombre de cada dispositivo o asistente. De sus tokens solo se guarda el hash.
          </li>
          <li>
            <strong>Simkl, si lo conectas:</strong> los permisos de acceso, cifrados, tus ajustes y
            el estado de la sincronización.
          </li>
          <li>
            <strong>Registros técnicos:</strong> la dirección IP, la fecha, la ruta visitada, la
            página de origen y el navegador. No incluyen lo que buscas. También se anotan errores,
            que pueden contener algún dato de la operación que falló.
          </li>
        </ul>
        <p>
          <strong>Lo que ven otras personas con cuenta:</strong> si tienen la misma obra en su
          colección, ven tu nombre de usuario, tu foto y tu comentario. Quien busque tu nombre de
          usuario ve también tu foto. Tus favoritas y lo que estás viendo, con el título y la
          portada, los ven solo tus amigos. En tu perfil puedes dejar que los vea cualquiera con
          cuenta, o nadie. Si envías una solicitud de amistad, la otra persona ve cuántas obras
          tenéis en común en ese momento, pero no cuáles.
        </p>
        <p>
          <strong>Lo que ven otras personas con cuenta en la comunidad:</strong> tus publicaciones y
          tus respuestas del foro, con tu nombre de usuario, tu foto y la obra que enlaces. Las ve
          cualquiera con cuenta, aunque no tenga esa obra en su colección. Nadie ve quién ha votado:
          de cada publicación solo se enseña el total de votos y si tú la has votado. Lo que escribe
          una cuenta suspendida deja de verse.
        </p>
        <p>
          El correo es obligatorio para tener cuenta, y también una contraseña o una cuenta de
          Google. Todo lo demás es opcional. No escribas en apuntes, biografía o chats datos
          delicados, como los de salud.
        </p>
        <p>
          Las fotos de perfil y las portadas que subes se pueden ver sin iniciar sesión si alguien
          tiene su dirección. Las capturas de un fallo, no. Al guardar cualquiera de ellas se
          eliminan sus metadatos, como la ubicación de la foto.
        </p>
      </LegalSection>

      <LegalSection title="Para qué y con qué base legal">
        <ul>
          <li>
            <strong>Darte el servicio:</strong> la cuenta, la biblioteca y las funciones que tú
            decides usar, como GlyphAI, Simkl, la extensión o los asistentes. La base es la
            ejecución de las condiciones de uso que aceptas (artículo 6.1.b del RGPD).
          </li>
          <li>
            <strong>Proteger y mantener GlyphLog:</strong> registros técnicos, límites de intentos,
            copias de seguridad y control del gasto de la IA. La base es el interés legítimo en que
            el servicio sea seguro, se pueda recuperar y se pueda pagar (artículo 6.1.f).
          </li>
          <li>
            <strong>Moderar la comunidad:</strong> revisar las denuncias y las cuentas suspendidas
            para que los comentarios, las publicaciones y los perfiles no se usen para molestar. La
            base es el interés legítimo en que la comunidad sea segura (artículo 6.1.f del RGPD).
          </li>
        </ul>
        <p>
          Las recomendaciones usan tu biblioteca para sugerirte obras. No tomamos decisiones
          automatizadas que tengan efectos legales o parecidos sobre ti.
        </p>
      </LegalSection>

      <LegalSection title="Quién recibe datos">
        <h3>Proveedores que hacen funcionar GlyphLog</h3>
        <ul>
          <li>
            <strong>Cloudflare:</strong> todo el tráfico entre tu navegador y GlyphLog pasa por su
            red, incluida tu dirección IP.
          </li>
          <li>
            <strong>Cloudflare Turnstile:</strong> al registrarte con contraseña, al pedir un enlace
            para recuperar la cuenta y al entrar tras varios fallos, analiza tu IP y señales del
            navegador para distinguir a las personas de los bots.
          </li>
          <li>
            <strong>Gmail (Google):</strong> envía los correos para recuperar la cuenta y confirmar
            tu dirección. Recibe tu correo y el texto del mensaje, con su enlace.
          </li>
          <li>
            <strong>Google Drive:</strong> guarda una copia de seguridad cifrada antes de salir de
            nuestro servidor.
          </li>
          <li>
            <strong>Amazon Web Services (Bedrock):</strong> ejecuta el modelo de IA de GlyphAI, en
            regiones de Estados Unidos. Solo recibe datos cuando usas una de estas funciones:
            <ul>
              <li>
                Chat: la conversación y hasta 200 obras de tu biblioteca, con estado, nota,
                progreso, géneros y apuntes. El asistente puede consultar más obras si hace falta.
              </li>
              <li>
                Recomendaciones: hasta 30 de tus obras puntuadas, con su nota, estado y géneros, y
                un resumen de tus gustos.
              </li>
              <li>Importación: el texto de la lista que quieres importar.</li>
              <li>Descubrimiento YouTube: el texto de los vídeos de los canales que indicas.</li>
            </ul>
            No enviamos tu correo ni tu contraseña, salvo que los escribas tú en esos textos.
          </li>
        </ul>
        <p>
          Las notas de voz del chat se convierten en texto en tu dispositivo. El audio no sale de él
          ni se guarda; solo recibimos el texto si lo envías.
        </p>
        <h3>Servicios que tú eliges usar</h3>
        <ul>
          <li>
            <strong>Entrar con Google:</strong> Google sabe que entras en GlyphLog y nos confirma
            quién eres.
          </li>
          <li>
            <strong>Simkl:</strong> si lo conectas, leemos tu biblioteca de allí cuando lo pides. Si
            además activas el envío, le mandamos los cambios de estado, progreso y nota.
          </li>
          <li>
            <strong>Tu propio asistente de IA:</strong> su proveedor recibe lo que el asistente
            consulte en GlyphLog.
          </li>
          {providers.length > 0 && (
            <li>
              <strong>Donaciones:</strong> si donas, {providers.map(({ name }) => name).join(' o ')}{' '}
              y el procesador de pago tratan tus datos según sus propias políticas de privacidad.
              GlyphLog no guarda tus datos de donación ni los vincula a tu cuenta.
            </li>
          )}
        </ul>
        <h3>Catálogos que consulta nuestro servidor</h3>
        <p>
          Para buscar obras y completar sus fichas preguntamos a AniList, IGDB (de Twitch), Trakt,
          Simkl y Steam. Para Descubrimiento YouTube, preguntamos a YouTube por los canales que
          indicas. Reciben el título, la obra o el canal, pero no tu dirección IP ni quién eres en
          GlyphLog.
        </p>
        <h3>Imágenes que tu navegador pide a otros sitios</h3>
        <p>
          Algunas imágenes vienen directamente de otros servidores, que reciben tu dirección IP y
          los datos habituales del navegador:
        </p>
        <ul>
          <li>
            Las portadas de AniList e IGDB, también en el inicio sin cuenta, y las de cualquier
            dirección externa guardada como portada.
          </li>
          <li>
            El avatar que ves si no has subido una foto, que genera DiceBear. Recibe el
            identificador interno de tu cuenta, un código que no contiene tu nombre ni tu correo. En
            los avatares de otras personas recibe un código derivado del suyo.
          </li>
        </ul>
        <p>Las imágenes de Trakt las sirve GlyphLog, así que Trakt no recibe tu dirección IP.</p>
      </LegalSection>

      <LegalSection title="Datos fuera del Espacio Económico Europeo">
        <p>
          GlyphAI se procesa en Estados Unidos, y Cloudflare y Google también pueden tratar datos
          allí. Según sus condiciones, Amazon, Cloudflare y Google se apoyan en el Marco de
          Privacidad de Datos UE-EE. UU. y en las cláusulas contractuales tipo de la Comisión
          Europea. Puedes consultarlas en{' '}
          <a className={LINK} href="https://aws.amazon.com/compliance/gdpr-center/">
            Amazon
          </a>
          ,{' '}
          <a className={LINK} href="https://www.cloudflare.com/cloudflare-customer-dpa/">
            Cloudflare
          </a>{' '}
          y{' '}
          <a className={LINK} href="https://policies.google.com/privacy/frameworks?hl=es">
            Google
          </a>
          , o pedirnos más información por correo.
        </p>
        <p>
          Los servicios que tú conectas y los sitios que sirven imágenes también pueden estar fuera
          del EEE y aplican sus propias políticas.
        </p>
      </LegalSection>

      <LegalSection title="Cookies y datos en tu navegador">
        <p>
          GlyphLog usa una sola cookie propia, <code>glyphlog_refresh</code>, para mantener tu
          sesión abierta. Dura 90 días desde el último uso. Es necesaria para la sesión, por eso no
          pedimos consentimiento. Tu navegador guarda además:
        </p>
        <ul>
          <li>
            El tema, las secciones plegadas y los canales de YouTube que añades. Se quedan ahí hasta
            que los cambies o borres los datos del sitio.
          </li>
          <li>La página a la que volver después de iniciar sesión, solo durante esa visita.</li>
          <li>
            Una copia de tu biblioteca, perfil y estadísticas para consultarlos sin conexión. Se
            borra al cerrar sesión. Si caduca, a los 7 o 30 días según el dato, deja de usarse.
          </li>
          <li>Los archivos de la aplicación, para que abra sin conexión. No llevan datos tuyos.</li>
          <li>
            El reconocimiento de voz, unos 35 MB, si aceptas descargarlo para las notas de voz.
            Tampoco lleva datos tuyos y se queda hasta que borres los datos del sitio.
          </li>
        </ul>
      </LegalSection>

      <LegalSection title="Extensión GlyphLog Companion" id="companion">
        <p>La extensión es opcional. No se usa el token de sesión (JWT) de la aplicación web.</p>
        <h3>Qué datos se tratan</h3>
        <ul>
          <li>
            Un código de emparejamiento de 6 caracteres, válido 5 minutos, generado en tu perfil.
          </li>
          <li>
            Un token de dispositivo independiente, guardado en chrome.storage.local y en GlyphLog
            como hash.
          </li>
          <li>
            El título de la obra que detecta en los sitios compatibles. Lo envía a GlyphLog
            automáticamente para buscarlo en tu biblioteca, y no se guarda si no lo añades.
          </li>
          <li>El progreso que tú envías (entrada, valor y nota opcional) a la API de GlyphLog.</li>
        </ul>
        <h3>Dónde se guarda</h3>
        <p>
          El token de dispositivo vive en el almacenamiento local de la extensión, junto al nombre
          del dispositivo. GlyphLog guarda el hash, el nombre del dispositivo y las fechas de uso.
          Caduca a los 90 días de inactividad. Puedes revocarlo en Perfil → Dispositivos. Si
          descartas un aviso, la dirección de esa página se recuerda en la pestaña hasta que la
          cierras, y no se envía a GlyphLog.
        </p>
        <h3>Sitios a los que accede</h3>
        <p>
          Companion habla con la API de GlyphLog y lee Crunchyroll, AnimeFLV y MangaDex solo para
          detectar el título y el episodio o capítulo que estás viendo. No solicita acceso a todas
          las páginas. Las portadas que muestra pueden venir de los sitios externos indicados
          arriba.
        </p>
      </LegalSection>

      <LegalSection title="Asistentes de IA y línea de comandos">
        <p>
          Puedes conectar un asistente, como Claude o Codex, con un token que creas en GlyphLog. El
          asistente puede consultar y cambiar tu biblioteca, y leer tu perfil, incluido el correo.
          La conversación ocurre en ese asistente y GlyphLog no la guarda. El token caduca a los 90
          días sin uso y puedes revocarlo en Perfil → Dispositivos.
        </p>
        <p>
          Usa el token y no escribas tu contraseña en el chat: la recibiría el proveedor del
          asistente. La línea de comandos guarda su acceso en un archivo de tu equipo y se conecta
          directamente a GlyphLog.
        </p>
      </LegalSection>

      <LegalSection title="Cuánto tiempo se conservan">
        <ul>
          <li>
            <strong>Cuenta, perfil, biblioteca, conversaciones y dispositivos:</strong> hasta que
            los borres o borres la cuenta. Los mensajes que nos mandas, hasta que la borres. Un
            dispositivo revocado deja de tener acceso, pero su registro se conserva hasta que borras
            la cuenta.
          </li>
          <li>
            <strong>Comentarios:</strong> hasta que los borres, borres de tu colección la obra de la
            que hablan o borres la cuenta. La copia de un comentario denunciado se conserva hasta
            que se borra la cuenta de quien lo escribió o la de quien lo denunció.
          </li>
          <li>
            <strong>Publicaciones, respuestas y votos del foro:</strong> hasta que los borres o
            borres la cuenta. Al borrar una publicación se van con ella sus respuestas y sus votos,
            y borrar de tu colección la obra enlazada no toca la publicación. La copia de una
            publicación denunciada se conserva aunque se borre la publicación, y se borra con la
            cuenta de quien la escribió o de quien la denunció.
          </li>
          <li>
            <strong>Sesiones:</strong> se eliminan 120 días después de caducar o cerrarse.
          </li>
          <li>
            <strong>Registros técnicos:</strong> no tienen un plazo fijo. Al llegar a un tamaño
            máximo, lo nuevo sustituye a lo más antiguo.
          </li>
          <li>
            <strong>Copias de seguridad:</strong> cada día copiamos la base de datos y las imágenes.
            Se conservan 14 días en el servidor y 60 días, cifradas, en Google Drive. Las copias que
            hacemos antes de una actualización se borran a los 60 días.
          </li>
          <li>
            <strong>Gasto de la IA:</strong> el importe, el modelo y la fecha de cada llamada se
            conservan sin plazo. Al borrar la cuenta dejan de estar vinculados a ti.
          </li>
        </ul>
      </LegalSection>

      <LegalSection title="Descargar tus datos y borrar la cuenta">
        <p>En Perfil → Tus datos puedes hacer las dos cosas sin escribirnos.</p>
        <p>
          <strong>Descargar mis datos</strong> te da un archivo JSON con tu cuenta y perfil, la
          biblioteca y su historial, las conversaciones, los dispositivos, las sesiones, el uso de
          GlyphAI, los mensajes que nos has mandado con sus capturas, tus comentarios, tus
          publicaciones y respuestas del foro, tus votos, tus amigos, las personas que bloqueas, las
          denuncias que has enviado y el estado de la conexión con Simkl. No incluye las portadas ni
          la foto de perfil, las contraseñas y tokens, los registros técnicos, el gasto de la IA ni
          lo que solo está en tu navegador. Tampoco te dice quién te ha bloqueado o denunciado.
          Puedes pedirnos por correo lo que falte.
        </p>
        <p>
          <strong>Borrar mi cuenta</strong> elimina al momento todo lo anterior de la base de datos
          y las imágenes que subiste, e intenta retirar el permiso de Simkl. No se puede deshacer.
          Quedan:
        </p>
        <ul>
          <li>Las copias de seguridad, hasta que caducan en los plazos de arriba.</li>
          <li>Los registros técnicos, hasta que se sustituyen.</li>
          <li>El gasto de la IA, sin vínculo contigo.</li>
          <li>Una portada tuya, si otra persona la usa en su biblioteca.</li>
          <li>Lo que ya se envió a Simkl o a tu asistente, que debes borrar allí.</li>
        </ul>
      </LegalSection>

      <LegalSection title="Tus derechos">
        <p>
          Puedes pedir el acceso a tus datos, su rectificación, su supresión, la limitación de su
          uso y su portabilidad, y oponerte a los tratamientos basados en el interés legítimo.
          Escribe a <LegalContact /> desde el correo de tu cuenta. Respondemos en el plazo máximo de
          un mes, que la ley permite ampliar en casos complejos.
        </p>
        <p>
          Si crees que no hemos tratado bien tus datos, puedes reclamar ante la{' '}
          <a className={LINK} href="https://www.aepd.es">
            Agencia Española de Protección de Datos
          </a>
          .
        </p>
      </LegalSection>

      <LegalSection title="Edad mínima">
        <p>
          Debes tener al menos 14 años para crear una cuenta. Si sabes que alguien menor de esa edad
          tiene una, escríbenos y la borraremos.
        </p>
      </LegalSection>

      <LegalSection title="Cambios">
        <p>
          Si cambia lo que hacemos con tus datos, actualizaremos esta página y su fecha. Las reglas
          de uso están en las{' '}
          <Link to="/terms" className={LINK}>
            condiciones
          </Link>
          .
        </p>
      </LegalSection>
    </LegalPage>
  )
}
