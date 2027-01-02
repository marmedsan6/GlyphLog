import { Link } from 'react-router-dom'
import { EntryCover } from '@/components/shared/library/entry-cover'
import type { ForumTalkedWork } from '@/services/forum.service'

/** Las obras enlazadas en las publicaciones más recientes. */
export function TalkedWorks({ works }: { works: ForumTalkedWork[] }) {
  return (
    <section>
      <h2 className="mb-3 font-display text-lg font-extrabold">Se habla de</h2>
      <ul className="grid grid-cols-3 gap-2">
        {works.map(({ post_id, work }) => (
          <li key={post_id}>
            <Link
              to={`/community/${post_id}`}
              title={work.title}
              className="block rounded-[3px] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
            >
              <EntryCover coverImage={work.cover_image} alt={work.title} />
            </Link>
          </li>
        ))}
      </ul>
    </section>
  )
}
