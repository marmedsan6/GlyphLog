// Géneros de AniList y de Trakt en español, con la tabla del diseño aprobado. Un género que
// no está en la tabla (o uno de IGDB) se muestra tal cual.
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
  // Solo de Trakt: series y películas.
  Animation: 'Animación',
  Biography: 'Biografía',
  Children: 'Infantil',
  Crime: 'Crimen',
  Documentary: 'Documental',
  Family: 'Familiar',
  'Game Show': 'Concurso',
  History: 'Historia',
  Holiday: 'Navidad',
  'Mini Series': 'Miniserie',
  Musical: 'Musical',
  News: 'Noticias',
  Reality: 'Telerrealidad',
  Short: 'Corto',
  Soap: 'Telenovela',
  Superhero: 'Superhéroes',
  Suspense: 'Suspense',
  'Talk Show': 'Entrevistas',
  War: 'Bélico',
  Western: 'Wéstern',
}

export function getGenreLabel(genre: string): string {
  return GENRE_LABELS[genre] ?? genre
}
