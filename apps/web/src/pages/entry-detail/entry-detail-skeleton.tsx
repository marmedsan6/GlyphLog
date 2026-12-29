import { Skeleton, SkeletonScreen } from '@/components/shared/skeleton'

export function EntryDetailSkeleton() {
  return (
    <SkeletonScreen label="Cargando la entrada…" className="space-y-4">
      <Skeleton className="h-10 w-40" />
      <div className="grid gap-6 md:grid-cols-[300px_1fr]">
        <Skeleton className="aspect-[3/4]" />
        <div className="space-y-4">
          <Skeleton className="h-8 w-3/4" />
          <Skeleton className="h-6 w-1/2" />
          <Skeleton className="h-6 w-1/3" />
          <Skeleton className="h-32 w-full" />
        </div>
      </div>
    </SkeletonScreen>
  )
}
