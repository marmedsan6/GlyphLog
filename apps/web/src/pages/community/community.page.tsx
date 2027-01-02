import { Link, useSearchParams } from 'react-router-dom'
import { Plus } from 'lucide-react'
import { ErrorState } from '@/components/shared/error-state'
import { SkeletonScreen } from '@/components/shared/skeleton'
import { Button } from '@/components/ui/button'
import { useForumOverview, useForumPosts } from '@/hooks/useForum'
import { cn } from '@/lib/utils'
import type { ForumFilters, ForumSort } from '@/services/forum.service'
import { getSaveErrorMessage } from '@/utils/api-errors'
import { forumSearch, parseForumFilters } from '@/utils/forum-sections'
import { PostCard, PostCardSkeleton } from './post-card'
import { SectionMenu } from './section-menu'
import { TalkedWorks } from './talked-works'

const SORTS: { value: ForumSort; label: string }[] = [
  { value: 'popular', label: 'Populares' },
  { value: 'recent', label: 'Recientes' },
]

export function CommunityPage() {
  const [searchParams, setSearchParams] = useSearchParams()
  const filters = parseForumFilters(searchParams)
  const { data: overview } = useForumOverview()
  const query = useForumPosts(filters)
  const newPost = filters.section ? `/community/new?section=${filters.section}` : '/community/new'

  function change(next: Partial<ForumFilters>): void {
    setSearchParams(forumSearch({ ...filters, ...next }))
  }

  // Si se publica algo mientras se pasa de página, una publicación puede llegar dos veces.
  const posts = [
    ...new Map(
      query.data?.pages.flatMap((page) => page.posts).map((post) => [post.id, post])
    ).values(),
  ]

  return (
    <div>
      <div className="rule-double mb-5 flex items-end justify-between gap-3">
        <SectionMenu filters={filters} overview={overview} onChange={change} />
        <Button asChild className="h-11 shrink-0">
          <Link to={newPost}>
            <Plus aria-hidden="true" />
            Publicar
          </Link>
        </Button>
      </div>

      <div className="grid items-start gap-8 xl:grid-cols-[minmax(0,1fr)_232px]">
        <div className="min-w-0">
          {(query.isPending || posts.length > 0) && (
            <div role="group" aria-label="Ordenar" className="mb-3 flex gap-4">
              {SORTS.map(({ value, label }) => (
                <button
                  key={value}
                  type="button"
                  aria-pressed={filters.sort === value}
                  onClick={() => change({ sort: value })}
                  className={cn(
                    'min-h-11 border-b-2 text-[13px] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
                    filters.sort === value
                      ? 'border-primary font-semibold text-foreground'
                      : 'border-transparent text-muted-foreground hover:text-foreground'
                  )}
                >
                  {label}
                </button>
              ))}
            </div>
          )}

          {query.isPending && (
            <SkeletonScreen label="Cargando la comunidad…" className="space-y-3">
              {Array.from({ length: 4 }, (_, index) => (
                <PostCardSkeleton key={index} />
              ))}
            </SkeletonScreen>
          )}
          {query.isError && !query.data && (
            <ErrorState
              message={getSaveErrorMessage(query.error)}
              onRetry={() => void query.refetch()}
            />
          )}
          {query.data && posts.length === 0 && (
            <div className="rounded-[4px] border-2 border-dashed border-border px-4 py-14 text-center">
              <p className="mb-4 text-sm text-muted-foreground">
                {filters.mine ? 'Aún no has publicado nada.' : 'Nadie ha publicado aquí todavía.'}
              </p>
              <Button asChild variant="outline" className="h-11">
                <Link to={newPost}>Publicar</Link>
              </Button>
            </div>
          )}
          {posts.length > 0 && (
            <ul
              aria-label="Publicaciones"
              // Al cambiar de sección se ven las de antes hasta que llegan las nuevas.
              aria-busy={query.isPlaceholderData}
              className={cn('space-y-3', query.isPlaceholderData && 'opacity-60')}
            >
              {posts.map((post) => (
                <PostCard key={post.id} post={post} />
              ))}
            </ul>
          )}
          {query.hasNextPage && (
            <Button
              type="button"
              variant="outline"
              className="mt-3 h-11 w-full"
              disabled={query.isFetchingNextPage}
              onClick={() => void query.fetchNextPage()}
            >
              Ver más publicaciones
            </Button>
          )}
        </div>

        <aside className="hidden xl:block">
          {overview && overview.works.length > 0 && <TalkedWorks works={overview.works} />}
          <Link
            to="/community/rules"
            className="mt-2 inline-flex min-h-11 items-center rounded-[3px] text-[13px] font-semibold underline underline-offset-4 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
          >
            Normas de la comunidad
          </Link>
        </aside>
      </div>
    </div>
  )
}
