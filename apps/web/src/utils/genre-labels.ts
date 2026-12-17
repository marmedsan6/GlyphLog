// Géneros de AniList en español, con la tabla del diseño aprobado. Un género que no
// está en la tabla (o uno de IGDB) se muestra tal cual.
const GENRE_LABELS: Record<string, string> = {
  Action: 'Acción',
  Adventure: 'Aventura',
  Comedy: 'Comedia',
  Drama: 'Drama',
  Fantasy: 'Fantasía',
  Romance: 'Romance',
  'Sci-Fi': 'Ciencia ficción',
  Mystery: 'Misterio',
  'Slice of Life': 'Recuentos de la vida',
  Sports: 'Deportes',
  Psychological: 'Psicológico',
  Supernatural: 'Sobrenatural',
  Horror: 'Terror',
  Music: 'Música',
  Mecha: 'Mecha',
  Thriller: 'Thriller',
  Ecchi: 'Ecchi',
  'Mahou Shoujo': 'Mahō shōjo',
}

export function getGenreLabel(genre: string): string {
  return GENRE_LABELS[genre] ?? genre
}
