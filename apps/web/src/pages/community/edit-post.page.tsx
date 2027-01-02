import { Navigate, useNavigate, useParams } from 'react-router-dom'
import { isAxiosError } from 'axios'
import { ErrorState } from '@/components/shared/error-state'
import { useForumPost } from '@/hooks/useForum'
import { getSaveErrorMessage } from '@/utils/api-errors'
import { BackLink } from './back-link'
import { PostFormSkeleton } from './new-post.page'
import { PostForm } from './post-form'
import { PostGone } from './post.page'

export function EditPostPage() {
  const { id = '' } = useParams<{ id: string }>()
  const navigate = useNavigate()
  const { data: post, error, refetch } = useForumPost(id)
  const back = `/community/${id}`
  const status = isAxiosError(error) ? error.response?.status : undefined

  if (!post && (status === 404 || status === 422)) return <PostGone />
  if (post && !post.own) return <Navigate to={back} replace />

  return (
    <div>
      <BackLink to={back}>Volver a la publicación</BackLink>
      <div className="rule-double mb-5">
        <h1 className="font-display text-[26px] font-extrabold leading-tight sm:text-4xl">
          Editar publicación
        </h1>
      </div>
      {!post && !error && <PostFormSkeleton />}
      {!post && error && (
        <ErrorState message={getSaveErrorMessage(error)} onRetry={() => void refetch()} />
      )}
      {post && (
        <PostForm
          key={post.id}
          post={post}
          cancelTo={back}
          onSaved={() => navigate(back, { replace: true })}
        />
      )}
    </div>
  )
}
