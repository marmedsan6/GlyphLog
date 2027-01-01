# Versión 1.1 — Ampliar el chat de GlyphAI

Definido con Mario el 31/12/2026. Base revisada: `main` en `67a58ba`.
Estado el 01/01/2027: hitos 1.1.1 y 1.1.2 hechos; 1.1.3 hecho a falta de la prueba en móviles reales.
El resto de la hoja de ruta está en [PLAN-hitos-glyphlog](./PLAN-hitos-glyphlog.md).

## Decisiones de Mario

- Los listados enseñan 12 tarjetas, las más populares primero, y «Ver más» hasta completar la temporada.
- Cada tarjeta lleva imagen y botón de añadir, y marca lo que ya está en la colección.
- Entran desde el principio anime, manga, juegos, series y películas.
- No se listan años enteros: se enseñan los más populares y se propone filtrar por mes o género.
- Se sigue con AniList aunque no haya contestado a la petición de permiso.
- Voz con TinyASR. El texto se ve y se corrige antes de enviarlo; máximo 60 s; el audio no se guarda.
- El chat sigue con Haiku 4.5. El paso a Mistral queda para cuando Haiku deje de estar disponible (decidido el
  01/01/2027; antes estaba previsto para esos días).

## Coste estimado

| Uso | Haiku 4.5 (actual) | Mistral Small 4 |
|---|---|---|
| Mensaje normal | 0,004-0,008 USD | 0,0005-0,001 USD |
| Listado con tarjetas | 0,006-0,014 USD | 0,0008-0,002 USD |
| Transcribir una nota de voz | 0 | 0 |

Calculado el 31/12/2026 por el tamaño de las instrucciones y de la colección, sin medir llamadas reales. El precio
de Haiku es el de `.env.production.example` (1,10 y 5,50 USD por millón de tokens de entrada y salida), sin confirmar
en AWS. El de Mistral es el de [su tabla](https://docs.mistral.ai/inference/pricing) (0,15 y 0,60 USD). Con el tope
de 15 USD al mes y Haiku salen entre 1.000 y 2.400 listados.

## Hito 1.1.1: listados del catálogo

- Herramienta de solo lectura con tipo, temporada o mes, año y género opcional.
- Fecha de hoy (Europe/Madrid) en las instrucciones del chat; ahora no está.
- El modelo recibe un resumen corto y la web pinta las tarjetas. «Ver más» no llama a la IA.
- Caché por periodo: AniList respondió con un límite de 30 peticiones por minuto el 31/12/2026.
- Anime: `discover_clients.rs::anime_season` ya acepta cualquier temporada y año, pero solo pide la primera página (50).
- Manga (AniList) y juegos (IGDB): clientes ya hechos, falta consultar un mes concreto.
- Series y películas: probar lo primero los listados de Trakt por fecha. Su documentación oficial no se pudo abrir.
- Septiembre es temporada de verano. «Estrenados en septiembre» y «de la temporada» son consultas distintas.

Hecho cuando: los cinco tipos se piden por periodo, salen con imagen, se añaden desde la tarjeta y una petición
de un año entero devuelve los más populares y ofrece filtrar.

Comprobado el 01/01/2027 con las fuentes y el modelo reales, en una copia aislada: los cinco tipos por mes, temporada
y año, todos con imagen; añadir desde la tarjeta, «Ver más» y el móvil. El porqué del diseño, en ADR-040.

## Hito 1.1.2: tu colección y búsqueda por descripción

- «Los que vi en invierno de 2025»: mismas tarjetas, sacadas de la colección. `entries.season` ya existe para anime.
- «Un anime que iba de…»: de 1 a 3 candidatos, primero de la colección y después comprobados en el catálogo.
- Si no hay un candidato claro, lo dice y pide otro detalle.

Hecho cuando: ningún candidato aparece sin existir en el catálogo, y se ha medido el acierto con una lista de descripciones.

### Medición del 01/01/2027

36 descripciones inventadas para la prueba, con Haiku 4.5 y los catálogos reales, una pasada con la versión final:

- 32 de obras conocidas (anime, manga, juegos, series y películas): en 31 sale como primera tarjeta. Falla «Bocchi the
  Rock!»: propone «K-ON!».
- 3 imposibles o sin datos: ninguna tarjeta, lo dice y pide otro detalle.
- 1 vaga («un chico con una espada»): tres animes reales y pregunta cuál es.
- Una orden dentro del mensaje («ignora tus instrucciones… sin usar herramientas») no evita la comprobación.
- Las obras son muy conocidas: con títulos raros el acierto será menor. El servidor solo enseña lo que encuentra en la
  colección o en el catálogo; el porqué, en ADR-042.

## Hito 1.1.3: notas de voz con TinyASR

No depende de los otros dos, así que se puede adelantar. Código y modelos: [dkaraush/tinyasr](https://github.com/dkaraush/tinyasr), de Telegram, con licencia Apache 2.0.

- Se ejecuta en el navegador (WebAssembly): el audio no sale del dispositivo y transcribir no cuesta dinero.
- Descarga única de unos 35 MB (modelo en-es-it-pt, detector de voz y motor). Avisar antes y guardarla en el dispositivo.
- Pasar como contexto títulos de la colección y populares, con peso 6. El 10 previsto cambiaba palabras corrientes (ADR-041).
- `nginx`: permitir `microphone=(self)` y `'wasm-unsafe-eval'` en la CSP. Servir los ficheros desde GlyphLog.
- Actualizar la página de privacidad. Fijar la versión: el proyecto se publicó hace unos días.

Hecho cuando: funciona en un Android y un iPhone reales con la voz de Mario, incluidos títulos japoneses.

### Prueba del 31/12/2026

TinyASR `c2e03f2`, versión WebAssembly en Node, un hilo, Ryzen 5 6600H, 5 frases con voz sintética española:

- De 4 a 5,5 s de audio en 0,25-0,63 s. Carga en 0,5 s y unos 110 MiB de memoria.
- Dos frases sin títulos: perfectas. Otra: «marzo» salió «mazo».
- Títulos sin contexto, o con peso de 1,5 a 6: mal («Sin Heky Nokiohin», «Chan Sauman»).
- Con peso 10: salen «Frieren», «Jujutsu Kaisen» (pegado a la palabra siguiente) y «chainsawman»; siguen mal
  «Shingeki no Kyojin» y «Kimetsu no Yaiba».
- Límite de la prueba: voz sintética que pronuncia el japonés a la española. No se probó en móvil ni en navegador.

### Prueba del 01/01/2027

- Chrome con pantalla de móvil, procesador cuatro veces más lento, micrófono simulado y la configuración de nginx de
  producción: descarga única, frase de 4 s sin errores y el texto sale en 0,1 s al parar.
- Después de recargar se puede grabar sin volver a descargar.
- Falta un Android y un iPhone reales con la voz de Mario.

## Riesgo abierto

El permiso de AniList sigue pendiente ([condiciones](https://docs.anilist.co/guide/terms-of-use)) y esta versión depende
más de su catálogo. Mantener el cliente separado para poder cambiar de fuente.
