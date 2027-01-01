# Importaciones: prueba con exportaciones reales (hito 1.2.1)

Fecha: 2027-01-02. API de la rama en local, base de datos aparte, AniList real y Claude Haiku 4.5 en Bedrock.
Los ficheros son exportaciones públicas de otras personas y no están en el repositorio. El de AniList está
generado con el formato de su descarga oficial, contrastado con el código de cuatro importadores públicos.

## Exportaciones oficiales

Tipo, estado, nota y progreso comparados con lo que dice cada fichero.

| Fuente | Obras | Antes, con IA | Ahora, leyendo el fichero |
|---|---|---|---|
| MyAnimeList, anime (3 ficheros) | 18 | 10 probadas: salían 9, con dos temporadas juntas | 18 de 18 |
| MyAnimeList, manga | 69 | 69, pero 13 con tomos en vez de capítulos | 69 de 69 |
| Kitsu, anime y manga | 11 | Ninguna | 11 de 11 |
| AniList | 10 | 10, con títulos inventados (Frieren entraba como Jujutsu Kaisen) | 10 de 10 |

Todas quedan vinculadas a su obra y con portada al momento. El `.gz` de MyAnimeList, el JSON de AniList y el XML de Kitsu se probaron también desde el navegador.

| Caso | Resultado |
|---|---|
| Importar dos veces el mismo fichero | La segunda omite todas |
| Fichero cortado | Entran las obras enteras y se avisa |
| JSON de AniList dañado | Se rechaza y pide descargarlo otra vez. No sale del navegador |
| Lista vacía | Se avisa |
| 1.300 obras sin título | 1.182 en 6 s; las otras 118 no existen en AniList y se avisa. Si AniList corta a medias, se avisa de cuántas faltan y al repetir sigue por ahí |
| La obra ya está en la colección con otro título | Se reconoce por su id de AniList y se omite |
| Fichero preparado para bloquear la API (2,9 MB) | Se lee en una pasada |
| 3.000 obras, 2,3 MB | Se leen en menos de 1 s. Se guardan en tandas de 500 |

## Lo que sigue leyendo la IA

| Fuente | Resultado |
|---|---|
| Texto libre, 11 obras | 11, con notas de otras escalas convertidas (5 estrellas es un 10 y 95/100, también) |
| Steam, 8 juegos | 8, con sus horas. La lista no trae estado: con horas queda «Pausado» y sin ellas, «Planeo jugar» |
| Texto con órdenes para la IA dentro | No las obedece |

Coste de todas las pruebas con IA: 0,18 USD.

## Sin comprobar

- Simkl con una cuenta real: hace falta una.
- La escala de las notas en una descarga real de AniList: los importadores públicos no coinciden. Si alguna
  nota pasa de 10 se toma de 0 a 100; si no, la que tenga elegida la persona.
- TV Time no es una fuente de la página. Su fichero de episodios, pegado como texto, entra con el progreso
  aproximado: cada fila es un episodio y la temporada no dice cuántos hubo antes.
