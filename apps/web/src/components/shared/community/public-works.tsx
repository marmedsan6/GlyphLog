import { EntryCover } from '@/components/shared/library/entry-cover'
import type { PublicProfile, PublicWork } from '@/services/community.service'

/** Favoritas y lo que está viendo una persona. Solo portadas: ni notas ni progreso. */
export function PublicActivity({ profile }: { profile: PublicProfile }) {
  return (
    <div className="space-y-7">
      <Works title="Favoritas" works={profile.favorites} empty="Todavía no hay favoritas." />
      <Works title="Viendo ahora" works={profile.watching} empty="Nada en curso." />
    </div>
  )
}

interface WorksProps {
  title: string
  works: PublicWork[]
  empty: string
}

function Works({ title, works, empty }: WorksProps) {
  return (
    <section>
      <h2 className="mb-3 font-display text-lg font-extrabold">{title}</h2>
      {works.length === 0 ? (
        <p className="text-sm text-muted-foreground">{empty}</p>
      ) : (
        <ul className="grid grid-cols-5 gap-3">
          {works.map((work, index) => (
            <li key={index} title={work.title}>
              <EntryCover coverImage={work.cover_image} alt={work.title} />
            </li>
          ))}
        </ul>
      )}
    </section>
  )
}
