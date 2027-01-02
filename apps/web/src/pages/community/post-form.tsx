import { useRef, useState, type FormEvent } from 'react'
import { Link } from 'react-router-dom'
import { ChevronDown } from 'lucide-react'
import { SpoilerField } from '@/components/shared/community/spoiler-field'
import { Button } from '@/components/ui/button'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu'
import { Input } from '@/components/ui/input'
import { useSaveForumPost } from '@/hooks/useForum'
import { toast } from '@/hooks/use-toast'
import type { ForumPost, ForumSection } from '@/services/forum.service'
import { getSaveErrorMessage, isRateLimitError } from '@/utils/api-errors'
import { FORUM_SECTIONS, SECTION_NAMES } from '@/utils/forum-sections'
import { hasContent } from '@/utils/spoiler-text'
import { MenuOption } from './menu-option'
import { SectionTile } from './section-mark'
import { WorkPicker, type PickedWork } from './work-picker'

const TITLE_MAX_LENGTH = 120
const TEXT_MAX_LENGTH = 4000

interface PostFormProps {
  // Con publicación, la edita.
  post?: ForumPost
  section?: ForumSection | null
  cancelTo: string
  onSaved: (post: ForumPost) => void
}

export function PostForm({
  post,
  section: initialSection = null,
  cancelTo,
  onSaved,
}: PostFormProps) {
  const save = useSaveForumPost(post?.id)
  const sectionRef = useRef<HTMLButtonElement>(null)
  const titleRef = useRef<HTMLInputElement>(null)
  const [section, setSection] = useState<ForumSection | null>(post?.section ?? initialSection)
  const [title, setTitle] = useState(post?.title ?? '')
  const [text, setText] = useState(post?.text ?? '')
  const [work, setWork] = useState<PickedWork | null>(post?.work ?? null)
  // `null` con obra elegida: es la que ya tenía la publicación, que puede no estar en la colección.
  const [entryId, setEntryId] = useState<string | null>(null)

  function handleSubmit(event: FormEvent): void {
    event.preventDefault()
    if (!section) {
      toast({ title: 'Elige una sección' })
      sectionRef.current?.focus()
      return
    }
    if (!hasContent(title)) {
      toast({ title: 'Ponle un título' })
      titleRef.current?.focus()
      return
    }
    // Las marcas de un trozo tapado se añaden sin pasar por el límite del campo.
    if (text.trim().length > TEXT_MAX_LENGTH) {
      toast({ title: `El texto no puede pasar de ${TEXT_MAX_LENGTH} caracteres` })
      return
    }
    save.mutate(
      {
        section,
        title: title.trim(),
        text: text.trim(),
        entry_id: entryId,
        keep_work: work !== null && entryId === null,
      },
      { onSuccess: onSaved }
    )
  }

  const limit = post ? '20 cambios' : '5 publicaciones'
  return (
    <form onSubmit={handleSubmit} className="max-w-2xl space-y-5">
      {save.isError && (
        <p
          role="alert"
          className="rounded-[3px] border border-destructive/40 bg-destructive/10 p-3 text-sm text-destructive"
        >
          {isRateLimitError(save.error)
            ? `Has llegado al límite de ${limit} por hora. Prueba dentro de un rato: lo que has escrito sigue aquí.`
            : getSaveErrorMessage(save.error)}
        </p>
      )}

      <div>
        <p id="post-section" className="mb-1.5 text-sm font-medium">
          Sección
        </p>
        <DropdownMenu modal={false}>
          <DropdownMenuTrigger
            ref={sectionRef}
            id="post-section-value"
            aria-labelledby="post-section post-section-value"
            className="flex min-h-11 w-full items-center gap-2.5 rounded-[3px] border border-border bg-card px-3 text-left text-sm font-medium hover:border-foreground/40 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
          >
            {section ? (
              <>
                <SectionTile section={section} />
                {SECTION_NAMES[section]}
              </>
            ) : (
              <span className="text-muted-foreground">Elige una sección</span>
            )}
            <ChevronDown aria-hidden="true" className="ml-auto h-4 w-4 text-muted-foreground" />
          </DropdownMenuTrigger>
          <DropdownMenuContent
            align="start"
            className="w-[var(--radix-dropdown-menu-trigger-width)]"
          >
            {FORUM_SECTIONS.map((item) => (
              <MenuOption
                key={item}
                selected={section === item}
                onSelect={() => setSection(item)}
                mark={<SectionTile section={item} />}
              >
                {SECTION_NAMES[item]}
              </MenuOption>
            ))}
          </DropdownMenuContent>
        </DropdownMenu>
      </div>

      <div>
        <label htmlFor="post-title" className="mb-1.5 block text-sm font-medium">
          Título
        </label>
        <Input
          id="post-title"
          ref={titleRef}
          value={title}
          onChange={(event) => setTitle(event.target.value)}
          maxLength={TITLE_MAX_LENGTH}
          autoComplete="off"
          aria-describedby="post-title-hint"
          className="h-11"
        />
        <p id="post-title-hint" className="mt-1.5 text-[13px] text-muted-foreground">
          Lo ve todo el mundo y no se puede tapar: no destripes nada aquí.
        </p>
      </div>

      <div>
        <label htmlFor="post-text" className="mb-1.5 block text-sm font-medium">
          Texto
        </label>
        <SpoilerField
          id="post-text"
          value={text}
          onChange={setText}
          rows={7}
          maxLength={TEXT_MAX_LENGTH}
        />
      </div>

      <WorkPicker
        work={work}
        onPick={(id, picked) => {
          setEntryId(id)
          setWork(picked)
        }}
        onRemove={() => {
          setEntryId(null)
          setWork(null)
        }}
      />

      {!post && (
        <p className="text-[13px] text-muted-foreground">
          Al publicar aceptas las{' '}
          <Link
            to="/community/rules"
            // En otra pestaña: aquí se perdería lo escrito.
            target="_blank"
            rel="noreferrer"
            className="font-semibold text-foreground underline underline-offset-4"
          >
            normas de la comunidad
          </Link>
          .
        </p>
      )}

      <div className="flex gap-2">
        <Button type="submit" className="h-11" disabled={save.isPending}>
          {post ? 'Guardar' : 'Publicar'}
        </Button>
        <Button asChild variant="outline" className="h-11">
          <Link to={cancelTo}>Cancelar</Link>
        </Button>
      </div>
    </form>
  )
}
