# Checklist de interfaz

Reglas para que la web no parezca hecha por una IA. Salen de la guía visual «How to unslop your UI, Part 1» de [@gkurttech](https://x.com/gkurttech/status/2136014514784989589) (24 de diciembre de 2026), traducidas a las decisiones que ya toma GlyphLog.

Se repasan antes de dar por terminado un cambio visual, porque casi todos los defectos de esta lista no rompen tests ni el typecheck: solo hacen que la pantalla parezca peor.

## Las diez reglas

### 1. Sin bordes de color a la izquierda

Una franja vertical de color en el borde de una tarjeta distingue categorías que el lector no necesita; en una lista, todas las filas acaban con su raya y ninguna destaca.

- Aquí las tarjetas llevan `border border-border` parejo. Lo que haya que distinguir va en el texto o en el orden.
- Se admite la raya solo cuando **es** el contenido: citas en `components/shared/chat/chat-message.tsx` y la línea de tiempo de `progress-timeline.tsx`.

### 2. Fuera el texto de relleno

Cada frase que explica lo que ya se ve se borra. El ejemplo de la guía es «Exporting lets you take your transactions out of Fernway and save them to a file that you can open in other tools»: cuatro líneas para decir que hay un botón de exportar.

- Aquí: `CardDescription`, notas al pie de formularios y párrafos que repiten el título. Si el botón dice «Importar», no hace falta explicar qué importa.
- La descripción se queda solo cuando dice algo que el usuario no puede deducir de la pantalla (qué formatos acepta, qué se pierde).

### 3. Nunca modales dentro de modales

Un `Dialog` no abre otro `Dialog`: se apilan dos capas, el foco se pierde y en móvil no cabe.

- Si un flujo necesita dos pasos, es una página o un panel dentro del mismo modal.
- Aquí los diálogos son de una capa: `reset-progress-modal`, `catalog-link-dialog`, `device-manager`. Si añades uno, no lo cuelgues de otro.

### 4. Copy en lenguaje llano

Sin jerga de marketing ni superlativos. «Tus ficheros, por fin gratis» es lo que no hay que escribir.

- Aquí: «Mi colección», «Sigue por aquí», «Añadir entrada». Verbo de acción y sustantivo, sin promesas.
- Los textos de interfaz van en español (regla del proyecto), también los `aria-label`.

### 5. Critícalo y borra más

Después de maquetar, se mira la pantalla y se quita un elemento más de los que parecen necesarios. Se empieza por sombras, iconos decorativos, separadores y contadores que nadie consulta.

### 6. Las insignias son para excepciones

Un `Badge` marca lo que se sale de lo normal: un fallo, algo revocado, algo pendiente, algo nuevo. No marca el tipo de entrada ni el estado corriente de una fila, porque entonces todas las filas llevan color y ninguna llama la atención.

- El tipo va como texto: `components/shared/library/type-tag.tsx` devuelve una etiqueta en versalitas, no una insignia.
- Los datos de una importación van en una línea (`pages/import/import-preview.tsx`); solo la confianza baja, que pide revisar, lleva insignia.
- Se mantienen como insignia: «Revocado» en `device-manager`, «Confianza baja» en la importación, «Nuevo» y «En tu lista» en las sugerencias de YouTube, y el estado de las propuestas del chat.
- Las variantes `anime`, `manga` y `game` de `components/ui/badge.tsx` ya no las usa nadie; se dejan para no tocar shadcn de más.

### 7. Sin saltos de maquetación

El esqueleto de carga tiene el mismo tamaño que el contenido que llega. Un `aspect-[2/3]` no puede sustituir a una fila de 56 px, ni al revés.

- Aquí: `CoverGridSkeleton` para las rejillas de portadas y `ContinueCardSkeleton` para las filas de «Sigue por aquí». Cada uno imita su tarjeta, no la del vecino.
- Comprobación: abre la pantalla con la red lenta y mira si algo se mueve al llegar los datos.

### 8. Toda la fila es clicable

Si una fila lleva a una ficha, el enlace la envuelve entera, no solo el título.

- Aquí lo hacen `CoverCard` (un `Link` con la tarjeta dentro) y `ContinueCard` (la portada y el título enlazan, el botón de paso hace su acción).
- Con selección múltiple, el envoltorio es `Selectable` y ocupa la fila completa.

### 9. Mira apps de verdad

Antes de inventar un patrón, se mira cómo lo resuelve una app que se usa a diario (Letterboxd, Goodreads, MyAnimeList, Backloggd) y se copia la estructura, no los colores.

### 10. Un solo esqueleto

Toda la web usa `Skeleton` y `SkeletonScreen` de `apps/web/src/components/shared/skeleton.tsx`.

```tsx
<SkeletonScreen label="Cargando tus entradas…">
  <Skeleton className="h-4 w-3/4" />
</SkeletonScreen>
```

- No se escriben bloques `animate-pulse` sueltos ni un segundo esqueleto por pantalla.
- Un `role="status"` por zona de carga, en el envoltorio y con su `aria-label`; los bloques de dentro van `aria-hidden`.

## Antes del commit

| Qué | Cómo |
| --- | --- |
| Código | `pnpm --filter web lint`, `pnpm --filter web typecheck` |
| Tests | `NODE_OPTIONS=--no-experimental-webstorage pnpm --filter web test` |
| Ojo | Mirar la pantalla en el navegador, en móvil y en escritorio, con los tres temas |

## Pendiente

Sitios que aún enseñan un `Badge` para un dato corriente y que se cambian cuando se toquen esas pantallas:

- `components/youtube/youtube-suggestion-card.tsx` y `components/shared/chat/chat-youtube-suggestion-list.tsx`: el tipo y la nota van en insignia.
- `components/shared/chat/chat-recommendation-list.tsx`: el tipo y los géneros van en insignia.
- `pages/recommendations/recommendation-metadata.tsx`: los géneros favoritos van en insignia, aunque ahí son un resumen y no una fila de lista.
