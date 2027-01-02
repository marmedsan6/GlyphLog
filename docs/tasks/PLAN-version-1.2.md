# Versión 1.2 — Listas, comunidad y cuenta

Definido con Mario el 01/01/2027. Base revisada: `main` en `a2dce93`.
Estado: 1.2.1, 1.2.2, 1.2.3 y 1.2.4 en producción desde el 02/01/2027, y 1.2.5 en desarrollo. Maquetas aprobadas: ver el final.
El resto de la hoja de ruta está en [PLAN-hitos-glyphlog](./PLAN-hitos-glyphlog.md).

Maqueta navegable: `docs/maquetas/1.2/glyphlog-1.2.html`, solo en `~/glyphlog-prod` de `pod02`. Git ignora esa carpeta porque lleva portadas reales y el repositorio es público.

## Regla de todos los hitos

1. **Maqueta primero.** No se escribe código del hito hasta que Mario aprueba la maqueta de sus pantallas, en ordenador y móvil.
2. Si al desarrollar hay que cambiar algo visible que no estaba en la maqueta, se vuelve a enseñar antes.
3. Después: desarrollo, pruebas, copia de la base de datos, despliegue con permiso y prueba de Mario en producción.

La maqueta de hoy cubre los cinco hitos. Se puede aprobar hito a hito.

## Lo que ya existe

| Petición | Estado en el código |
|---|---|
| Descubrimiento YouTube en el «+» del chat | Hecho. Falta recordar los canales, que solo lo hace la página que se va a quitar |
| Recuperar la contraseña | Hecho con un código que se enseña una vez al registrarse (ADR-034). Las cuentas anteriores no lo tienen hasta que lo generan en su perfil |
| Vincular Google a una cuenta con contraseña | No existe, aunque el mensaje de error de la API dice que se haga «desde tu perfil» |
| Series y películas por mes | Hecho para el chat (Trakt). Falta llevarlo a Inicio |
| Importar listas | Hecho, con pruebas automáticas. Falta comprobarlo con exportaciones reales de cada sitio |

## Hito 1.2.1: retoques, feedback e importaciones

- **Descubrir:** se quitan la página y su entrada del menú. `/discover/youtube` lleva al chat. El «+» guarda hasta 5 canales; los ya guardados se conservan.
- **Inicio:** «Estrenos de series» y «Estrenos de películas», con «Este mes» y «Mes que viene», también sin sesión.
- **Ocultar tipos:** un interruptor por tipo (anime, manga, juegos, series y películas) en «¿Qué te interesa?», que se abre con «Elegir qué me interesa» en Inicio y está también en el perfil. Se guarda en la cuenta y siempre queda al menos uno encendido. Lo apagado desaparece de Inicio al momento y deja de salir en las sugerencias; sin anime se van la temporada, sus cifras y «Para ti». No se borra nada: sigue en la colección y en «Sigues viendo», y su filtro solo se oculta si no hay ninguna obra de ese tipo. El buscador no cambia.
- **Companion:** etiqueta «Beta», aviso de que puede fallar y enlace para avisar de un fallo.
- **Feedback:** «¿Echas algo en falta?» en el menú del perfil, con tres tipos: me falta algo, algo falla y otra cosa. Los errores llevan página, navegador y versión, y admiten una captura. Se guarda en la base de datos y Mario lo lee en un buzón que solo ve su cuenta. Límite de envíos por persona.
- **Importaciones:** comprobar con ficheros reales MyAnimeList (XML y .gz), AniList, Kitsu, Steam, texto libre y Simkl, en una copia aislada. Por cada fuente: cuántas obras entran, cuántas con el tipo, estado, nota y progreso correctos, y qué pasa con duplicados, listas largas y ficheros rotos. Los fallos se corrigen en este hito.

Hecho cuando: no queda ningún enlace a Descubrir, Inicio enseña los cinco tipos, un mensaje de prueba llega al buzón y hay una tabla de resultados por fuente de importación.

Hace falta de Mario: sus exportaciones reales (ha dicho que las pasa) y una cuenta de Simkl. Analizar listas gasta IA: tope de 2 USD.

## Hito 1.2.2: listas

- «Mi colección» sigue siendo el registro completo. «Mis listas» agrupa obras que ya están en ella.
- **Favoritas:** la tiene todo el mundo y no se borra. Corazón en las portadas y en la ficha.
- **Listas propias**, de dos clases: la que llena la persona desde cada ficha, y la que se llena sola con filtros (tipo, estado, género y nota mínima).
- Borrar una lista no borra obras. Borrar una obra de la colección la quita de sus listas.
- En el móvil, «Biblioteca» pasa a llamarse «Colección», como en el ordenador.

Hecho cuando: una obra de cada tipo entra en Favoritas y en una lista propia, y una lista con filtros cambia sola al cambiar la nota o el estado. La exportación de la cuenta incluye las listas.

## Hito 1.2.3: recuperar la cuenta y freno a los bots

- **Enlace por correo**, válido una hora y una sola vez. La respuesta es la misma exista o no la cuenta. Al cambiar la contraseña se cierran las demás sesiones, como ahora.
- **Se mantiene** el registro con contraseña. El código de recuperación se quita (Mario, 02/01/2027): el enlace lo sustituye.
- **Vincular Google** desde el perfil, con la sesión abierta.
- **Correo confirmado** para poder publicar en la comunidad. Las cuentas de Google ya lo tienen.
- **Captcha** (Cloudflare Turnstile) en registro y recuperación, y en el acceso tras varios fallos. Se comprueba en el servidor.

Coste, comprobado el 01/01/2027:

| Pieza | Gratis | Fuente |
|---|---|---|
| Gmail por SMTP (correo) | Unos 500 al día | [Límites](https://support.google.com/mail/answer/22839) |
| Turnstile (captcha) | 20 widgets | [Planes](https://developers.cloudflare.com/turnstile/plans/) |

Resend, la primera idea, no admite `qzz.io` por ser un dominio público gratuito (02/01/2027). Mario eligió enviar desde la cuenta de Gmail de GlyphLog: la prueba llegó a la bandeja de entrada de Gmail y a la de la Universidad de Sevilla. Falta probar Outlook. **Lo primero del hito es esa prueba:** si el correo no llega a Gmail y Outlook, o cae en spam, se decide entre quedarse con el código o dejar solo Google. Cambia la ADR-034, que descartó el correo para no depender de un tercero, y añade dos proveedores a la página de privacidad.

Hecho cuando: una cuenta de prueba recupera el acceso desde Gmail y desde Outlook, un enlace usado o caducado no vale, y un registro sin captcha válido se rechaza.

## Hito 1.2.4: comentarios y amigos

En producción desde el 02/01/2027 (PR 115). Mario aprobó la maqueta v4 el 02/01/2027, con dos cambios respecto a la anterior: los spoilers se tapan por trozos y se quita «Me ha servido».

- **Comentarios** en una pestaña de la ficha: uno por persona y obra, con «Recomendada» o «No recomendada», como en Steam. Al publicar se guarda cuánto llevaba quien comenta; el progreso de hoy no se enseña. Los ve cualquiera con cuenta que tenga esa obra en su colección.
- **Spoilers por trozos:** lo que destripa la historia va dentro del texto, entre barras dobles, `||así||`, y la web lo tapa hasta que se pulsa. Se tapa el trozo, no el comentario entero. Lo pidió Mario el 02/01/2027, en lugar de la casilla de la maqueta.
- **Se quita «Me ha servido»** (Mario, 02/01/2027): no estaba en el plan y, con tan pocas cuentas, no aporta.
- **Mínimo para comentar:** 3 episodios (o todos, si tiene menos), 5 capítulos o 1 tomo, 2 horas de juego o la película vista. Una obra completada siempre vale, y el mínimo se exige al publicar, no al editar.
- **Para participar:** correo confirmado, nombre de usuario y no estar suspendido. Hay que elegir el nombre de usuario antes: al registrarse no se pide.
- **Amigos** en el perfil: solicitud por nombre de usuario, aceptar, rechazar, quitar y bloquear. Bloquear borra la amistad y oculta a cada uno del otro; el perfil responde 404, igual que si no existiera.
- **Privacidad:** por defecto, solo los amigos ven tus favoritas y lo que estás viendo, con título y portada. Se puede cambiar a cualquiera con cuenta o a nadie, y lo decide el servidor. El correo, las notas personales y la puntuación no se enseñan nunca.
- **Moderación:** denunciar, bloquear, un límite de 20 comentarios, 20 solicitudes y 20 denuncias por hora y cuenta, y buzón para borrar, suspender o descartar.
- **Suspender** borra el comentario denunciado, oculta los demás e impide comentar y enviar solicitudes. La cuenta conserva su colección y la suspensión se puede quitar.
- El perfil tiene tres pestañas: Amigos, Lo que ven los demás y Ajustes (`/profile?tab=ajustes`). La migración es `0015_community`.

Límites: el progreso lo apunta cada uno, así que el mínimo frena comentarios a la ligera, pero no demuestra que se haya visto la obra. Solo hay comentarios en obras vinculadas al catálogo; las escritas a mano no comparten ficha.

Hecho cuando: con dos cuentas se comprueba el mínimo de cada tipo, que una persona bloqueada no ve ni escribe, que un perfil privado no se filtra por la API y que una denuncia llega al buzón.

## Hito 1.2.5: foro

En desarrollo. Mario aprobó la maqueta v7 el 02/01/2027, con el diseño «Portadas».

La [spec del foro](../specs/SPEC-foro.md) fija el alcance completo y no se repite aquí: secciones,
votos positivos, respuestas de un solo nivel, obra enlazada, spoilers, límites por hora y cuenta,
moderación compartida con los comentarios y las normas en las condiciones de uso. Ahí están también
los criterios de aceptación y el contrato de la API. Las decisiones, con sus motivos, en la
[ADR-049](../../memory-bank/decisions.md#adr-049).

«Comunidad» entra en el menú lateral y en la barra inferior. Las condiciones de uso y la política de
privacidad describen ya el foro.

Queda fuera: mensajes privados, votos negativos, imágenes, grupos y notificaciones fuera de la web.

## Orden

De 1.2.1 a 1.2.5, seguidos. La cuenta va antes que la comunidad porque abrir textos públicos sin captcha ni correo confirmado invita al spam. Google Play sigue el último; antes habrá que mirar lo que exige a las apps con contenido de usuarios.

## Decidido por Mario el 01/01/2027

1. Recuperación: enlace por correo con Resend y el código como reserva. Si el correo no llega bien, se decide entre solo el código y solo Google.
2. Nombre: «Mis listas».
3. Mínimos para comentar: 3 episodios, 5 capítulos, 2 horas de juego o la película vista.
4. Favoritas y lo que se está viendo: solo amigos por defecto, y cada persona puede cambiarlo.

## Maquetas aprobadas

Mario aprobó el 01/01/2027, en la maqueta v2, las pantallas de 1.2.1, 1.2.2 y 1.2.3.

Mario aprobó el 02/01/2027, en la maqueta v4, las pantallas de 1.2.4: comentarios con spoilers por trozos, amigos, perfil con sus tres pestañas y moderación.

Mario aprobó el 02/01/2027, en la maqueta v7, las pantallas de 1.2.5: el foro con el diseño «Portadas», sus seis secciones, la publicación, sus respuestas y las normas de la comunidad.

Faltan por aprobar las de confirmar el correo y las del captcha al recuperar la cuenta y al entrar.
