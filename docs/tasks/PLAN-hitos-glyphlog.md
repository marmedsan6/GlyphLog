# Plan de hitos — GlyphLog

> **Actualizado:** 1 de enero de 2027
> **Qué es:** hoja de ruta por hitos. Recoge lo que ya está en producción y lo pendiente, con sus criterios de aceptación.
> El estado del código manda sobre este documento: si uno lo contradice, avisa y se corrige.

---

## Resumen

| Hito | Qué | Estado |
|---|---|---|
| 1. Cimientos | Backend en Rust, migración de la base y despliegue en `pod02` | Cerrado, salvo borrar el backend Python (`apps/api`) |
| 2. Biblioteca nueva | Colección nueva, edición directa en la ficha y tres fallos pequeños | En producción (PR 87) |
| 3. Ficha completa | Pestañas, notas externas, episodios, relacionados y vínculo con el catálogo | En producción (PR 88) |
| 3 bis. Conectar Simkl | Traer la lista de Simkl, enviar cambios y desconectar | En producción (PR 89 y 90) |
| 4. Móvil | Web instalable, sesión duradera, borrar cuenta y recuperar contraseña | En producción (PR 98) |
| 5. Series y películas | Tipos y catálogos nuevos, también en la sincronización con Simkl | En producción (PR 99); la sincronización con Simkl de series y películas, la importación con progreso y el zip de la extensión también |
| 6. Google Play | Publicar la app Android con 14 días de prueba cerrada | Pendiente |
| 7. Resistencia y seguridad | Aguantar abuso, no filtrar datos y no gastar cuota ajena | Cerrado y desplegado el 1/1/2027 |
| 8. Donaciones y monetización | Que quien quiera pueda aportar dinero, sin estropear la experiencia | Cerrado y en producción el 1/1/2027 (PR 110), solo con Ko-fi |
| Versión 1.1. Ampliar el chat de GlyphAI | Listados del catálogo con tarjetas, búsqueda por descripción y notas de voz | Hecha y en producción el 1/1/2027 (PR 106, 107 y 108) |
| 1.2.1. Retoques, feedback e importaciones | YouTube en el chat, series y películas en Inicio, Companion beta, feedback e importaciones comprobadas | En producción desde el 2/1/2027 (PR 113) |
| 1.2.2. Listas | Favoritas y listas propias, a mano o con filtros | En producción desde el 2/1/2027 (PR 114) |
| 1.2.3. Cuenta | Recuperar la contraseña por correo, vincular Google y captcha | En producción desde el 2/1/2027 (PR 112) |
| 1.2.4. Comentarios y amigos | Comentarios en cada ficha con un mínimo, amigos y moderación | En producción desde el 2/1/2027 (PR 115) |
| 1.2.5. Foro | Sección Comunidad con publicaciones, respuestas y votos | En desarrollo; maqueta aprobada |

Fuera de los hitos: el permiso de AniList (solicitado, sin respuesta) y pasar GlyphAI de AWS a Mistral cuando Haiku deje de estar disponible.

---

## Hito 1 — Cimientos

Cerrado: backend activo en `apps/api-rust`, migración adoptada sin tocar datos y despliegue en el mini PC.

**Queda suelto:** borrar `apps/api` (backend Python sin uso). Toca a partir del 5 de enero, si producción sigue bien; está preparado en la rama `chore/borrar-python`, que hay que actualizar con `main` antes de usarla.

## Hito 2 — Biblioteca nueva

En producción. La colección nueva, la edición directa desde la ficha y tres fallos menores. El comentario opcional al apuntar un avance queda fuera.

## Hito 3 — Ficha completa

En producción. Resumen, Episodios (Duración en juegos), Datos, Relacionado e Historial; notas de IMDb, MyAnimeList y Simkl junto a la propia; marcar hasta un episodio; aviso del próximo estreno; añadir obras relacionadas; vincular entradas escritas a mano con el catálogo.

**Limitaciones conocidas y aceptadas:** visitas simultáneas a una obra sin datos recientes hacen cada una su consulta al catálogo; `--purge-source` exige dejar de usar la fuente antes de borrar sus datos.

## Hito 3 bis — Conectar Simkl

En producción. Cada persona puede conectar su cuenta, revisar su lista antes de confirmarla, activar el envío de cambios y desconectar. Nadie está obligado a usarlo: las notas se piden con la clave de la app.

**Pendiente de comprobar:** el recorrido con una cuenta real de Simkl. No consta ningún intento.

## Hito 4 — Móvil

En producción (PR 98). Que la web se use como una app en el móvil sin pasar por ninguna tienda.

- Web instalable (PWA): manifiesto, iconos, pantalla completa y funcionamiento con mala cobertura.
- La sesión no caduca a la hora: renovación silenciosa mientras la app está abierta.
- Borrar la cuenta desde Perfil, con confirmación y sin dejar datos huérfanos.
- Recuperar la contraseña sin depender del correo.
- Repaso de toda la interfaz en pantallas pequeñas (`Emparejar nuevo dispositivo` se sale de su tarjeta).

**Criterio:** instalada en un Android real y en un iPhone, los cuatro recorridos completos sin teclado ni zoom, y las pruebas E2E en móvil en verde.

## Hito 5 — Series y películas

En producción (PR 99). GlyphLog entiende ya series y películas, con temporadas y episodios.

- Tipos nuevos en la base, la API, la web, el MCP, la CLI y la extensión.
- Catálogo de Trakt para las dos, con sus temporadas, sus fechas de emisión y sus imágenes (ADR-036).
- Sincronización con Simkl de series y películas, con el mismo modelo de confirmación que el anime.
- Importación desde otras fuentes y búsqueda global que las incluyan.

**También en producción:** la sincronización con Simkl de series y películas, la importación de listas que conserva el progreso y el zip de la extensión, que se construye con la imagen de la web.

**Criterio:** un usuario puede seguir una serie con temporadas, una película y un anime sin que cambie nada de lo que ya tenía.

## Hito 6 — Google Play

Publicar la app Android de GlyphLog.

**Antes de publicar:** ocultar el enlace de donar dentro de la app Android. Los donativos se enlazan solo
en la web y en la PWA (hito 8), porque la política de pagos de Google no aclara si un enlace a Ko-fi cabe
dentro de la app.

**Coste verificado el 29/12/2026** ([cuenta de desarrollador](https://support.google.com/googleplay/android-developer/answer/6112435)):

- **25 USD una sola vez:** la ayuda de Google dice literalmente «There is a US$25 one-time registration fee». Por cuenta, no por app, sin renovación anual.
- **Comisión:** 0 % mientras la app sea gratuita y no venda nada digital dentro. Si algún día vende, la tarifa depende del mercado y del programa: 15 % hasta 1 M USD al año en el tramo bonificado, 30 % por encima; las suscripciones renovables, 15 %.
- **Prueba cerrada:** las cuentas personales creadas después del 13/11/2023 necesitan **12 personas** probando **14 días seguidos** antes de poder pedir acceso a producción. De ahí las 12 personas de prueba del plan.
- **Alternativas gratis:** web instalable (hito 4), Samsung Galaxy Store (sin alta ni cuota; el desarrollador se queda el 80 %, el 85 % en suscripciones) y Huawei AppGallery (alta gratis; comisión según contrato y región). Amazon Appstore dejó de aceptar apps nuevas para móviles Android en febrero de 2025. F-Droid exige software libre.
- **APK directo:** ya no es del todo gratis. En dispositivos Android certificados hace falta verificación de desarrollador: cuenta limitada sin cuota para aficionados, con tope de dispositivos, o consola completa por los mismos 25 USD.
- **Aparte:** el dominio propio se paga al registrador, no a Google. `glyphlog.qzz.io` es de un túnel gratuito.

**Criterio:** ficha lista con capturas, política de privacidad y borrado de cuenta; 12 personas probando 14 días; la app instalada desde Play sin fallos en los cuatro recorridos del hito 4.

## Hito 7 — Resistencia y seguridad

**Cerrado el 1/1/2027.** Cada prueba, su comando y su resultado: [informe del hito 7](./TEST-hito-7-resistencia-seguridad.md).

Demostrar, con pruebas ejecutadas, que GlyphLog aguanta a mucha gente a la vez, que nadie puede gastar la cuota de IA de otro y que no se puede leer ni tocar datos ajenos.

**Alcance**

- **Carga:** 1.000 clientes simultáneos sobre una copia de producción, en las rutas más caras (ficha, inicio, búsqueda, progreso, notas externas). Medir latencia p95, errores 5xx, CPU, memoria y saturación del pool de conexiones.
- **Coste de IA (GlyphAI):** intentar agotar la cuota con ráfagas, cuentas nuevas, reintentos concurrentes y cambios de origen. Comprobar límites por usuario, por IP y por sesión, y que exista un tope de gasto diario que no se pueda saltar.
- **Cuotas de terceros:** AniList, IGDB, Steam y Simkl. Que las claves no se puedan usar desde fuera, que la caché impida multiplicar llamadas y qué se ve al llegar al límite del proveedor.
- **Autorización:** recorrer todos los endpoints con dos cuentas y comprobar que ninguna lee ni escribe datos de la otra. Incluye API, MCP, CLI y extensión.
- **Sesiones:** caducidad, revocación, cookies, CSRF, fuerza bruta en acceso y recuperación, y qué pasa al cerrar sesión en un dispositivo.
- **Entradas:** subida de imágenes (tamaño, tipo real, contenido), textos de usuario (XSS), consultas (inyección), cabeceras, CORS.
- **Servicios:** puertos cerrados salvo el túnel, dependencias con vulnerabilidades conocidas (`cargo audit`, `pnpm audit`), imágenes Docker sin secretos, copia de seguridad restaurada de verdad.
- **Registro:** qué se escribe en los logs y que no aparezcan datos personales, tokens ni contraseñas.

**Criterio:** informe con cada prueba, el comando usado y su resultado; los fallos graves corregidos, cada uno con su test; los topes de gasto comprobados por escrito; nada de «creo que aguanta».

**Límites:** todo se hace contra una copia, nunca contra producción sin avisar. Las pruebas de carga se anuncian antes y se acotan en el tiempo.

## Hito 8 — Donaciones y monetización (nuevo)

**Decidido el 1/1/2027** ([ADR-043](../../memory-bank/decisions.md#adr-043)): la web enlaza a Ko-fi y no
cobra nada por su cuenta. GitHub Sponsors queda para el futuro: la web ya lo admite y basta con rellenar su dirección. No hay webhooks, ni tablas, ni datos de quien dona: cuánta gente
aporta se mira en el panel de Ko-fi. Hay una página pública `/support` que cuenta en qué se
gasta el dinero (servidor, dominio, IA), sin importes.

**Cerrado por Mario el 1/1/2027.** `/support` está en producción. Queda vigilar el umbral de 150 USD al mes de AniList y de Simkl.

Que quien quiera pueda aportar dinero sin interrumpir a nadie y sin incumplir las condiciones de las tiendas.

**Alcance**

- **Vía:** Ko-fi; GitHub Sponsors, más adelante. Los costes y las alternativas descartadas, en el ADR-043.
- **Colocación:** enlace discreto en el pie de la web y en Perfil. Sin ventanas emergentes, sin recordatorios y sin bloquear ninguna función.
- **Cumplimiento en la app:** la política de pagos dice que el sistema de Google **no debe usarse** con «tax exempt donations» y, a la vez, restringe llevar al usuario a métodos de pago externos. La propina a una persona queda en una zona que el texto no aclara: existe la excepción de pagos entre particulares, pero la política no dice si cubre un enlace a Ko-fi, Stripe o PayPal. Conclusión práctica: las donaciones se cobran y se enlazan fuera de la app de Play (web, PWA), y dentro de la app no se pone botón de donar salvo que se resuelva por escrito con Google. Si un pago desbloquea cualquier función o contenido, la regla general es Play Billing.
- **Fiscalidad:** lo que se recibe es ingreso y se declara. Si pasa de esporádico, valorar alta de autónomo o asociación. No es asesoría fiscal: consultarlo.
- **Otras vías, de menos a más fricción:** donativos, suscripción con funciones extra (Play Billing si va dentro de la app), enlaces de afiliado en juegos y anime/manga, patrocinio de una sección, anuncios (solo si algún día el tráfico lo justifica; hoy no).
- **Medición:** el panel de Ko-fi. GlyphLog no cuenta ni identifica a quien dona.
- **Transparencia:** decir en qué se gasta el dinero que entra (servidor, dominio, APIs de IA).

**Criterio:** una vía elegida y documentada con su coste real; enlace visible en la web y en Perfil; recorrido completo probado con un pago real pequeño y su reembolso; ninguna función depende de donar.

## Versión 1.1 — Ampliar el chat de GlyphAI

Hoy el chat solo consulta tu colección y propone cambios en ella; no mira ningún catálogo. La versión 1.1 son tres hitos, definidos con sus criterios, costes y riesgos en [PLAN-version-1.1](./PLAN-version-1.1.md):

- **Hito 1.1.1. Listados del catálogo:** anime por temporada, y manga, juegos, series y películas por mes, en tarjetas con imagen y botón de añadir.
- **Hito 1.1.2. Tu colección y búsqueda por descripción:** «los que vi en invierno de 2025» y «un anime que iba de…».
- **Hito 1.1.3. Notas de voz:** transcritas en el propio dispositivo con TinyASR. Se puede adelantar.

## Versión 1.2 — Listas, comunidad y cuenta

Son cinco hitos independientes: cada uno se aprueba, se desarrolla y se despliega por separado. Están definidos con sus criterios, costes y límites en [PLAN-version-1.2](./PLAN-version-1.2.md). **Ninguno se empieza a programar hasta que Mario aprueba la maqueta de sus pantallas.**

- **Hito 1.2.1. Retoques, feedback e importaciones:** Descubrir pasa al chat, series y películas en Inicio, Companion como beta, un sitio para enviar feedback e importaciones comprobadas con listas reales.
- **Hito 1.2.2. Listas:** Favoritas para todo el mundo y listas propias, a mano o con filtros.
- **Hito 1.2.3. Cuenta:** recuperar la contraseña con un enlace por correo sin coste, vincular Google y captcha.
- **Hito 1.2.4. Comentarios y amigos:** comentarios en cada ficha con un mínimo visto, leído o jugado, amigos en el perfil y moderación.
- **Hito 1.2.5. Foro:** sección Comunidad con publicaciones, respuestas y votos.

---

## Orden

1. **Hito 1.2.1** (Retoques, feedback e importaciones).
2. **Hito 1.2.2** (Listas).
3. **Hito 1.2.3** (Cuenta): antes de la comunidad, para no abrir textos públicos sin captcha ni correo confirmado.
4. **Hito 1.2.4** (Comentarios y amigos).
5. **Hito 1.2.5** (Foro).
6. **Hito 6** (Google Play): va el último, por decisión de Mario (1/1/2027). Así la prueba de 14 días se hace con la app ya completa.

---

## Fuentes

Comprobadas el 29/12/2026. Las condiciones de las tiendas cambian: vuelve a mirarlas antes de pagar nada.

| Dato | Fuente |
|---|---|
| Alta de 25 USD, una vez | [Play Console Help: empezar](https://support.google.com/googleplay/android-developer/answer/6112435) |
| 12 personas y 14 días de prueba cerrada | [Play Console Help: requisitos de prueba](https://support.google.com/googleplay/android-developer/answer/14151465) |
| Política de pagos y donativos | [Play Console Help: Payments](https://support.google.com/googleplay/android-developer/answer/18977446) |
| Comisiones de Google Play | [Play Console Help: tarifas de servicio](https://support.google.com/googleplay/android-developer/answer/112622) |
| Samsung Galaxy Store, sin alta | [Samsung Developer: FAQ](https://developer.samsung.com/faq) |
| Huawei AppGallery, alta gratis | [Huawei: verificación de identidad](https://developer.huawei.com/consumer/en/doc/help/identityverfication-0000001053292680/) |
| Amazon deja los móviles Android | [Aviso de Amazon (febrero 2025)](https://developer.amazon.com/apps-and-games/blogs/2025/02/upcoming-changes-to-amazon-appstore-for-android-devices-and-coins-program) |
| F-Droid exige software libre | [F-Droid: política de inclusión](https://f-droid.org/docs/Inclusion_Policy/) |
| Verificación de desarrollador para APK suelto | [Android: preguntas frecuentes](https://developer.android.com/developer-verification/guides/faq) |
