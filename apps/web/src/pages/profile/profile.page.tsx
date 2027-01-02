import { useSearchParams } from 'react-router-dom'
import { ErrorState } from '@/components/shared/error-state'
import { Skeleton, SkeletonScreen } from '@/components/shared/skeleton'
import { Tabs } from '@/components/shared/tabs'
import { useFriends } from '@/hooks/useFriends'
import { useProfile } from '@/hooks/useProfile'
import { getSaveErrorMessage } from '@/utils/api-errors'
import { PROFILE_TABS, type ProfileTab } from '@/utils/profile-path'
import { FriendsTab } from './friends-tab'
import { PublicTab } from './public-tab'
import { SettingsTab } from './settings-tab'

export function ProfilePage() {
  const [params, setParams] = useSearchParams()
  const { data: profile, isLoading, error, refetch } = useProfile({ fresh: true })
  const friends = useFriends()
  const pending = friends.data?.incoming.length ?? 0

  const requested = params.get('tab')
  const active = PROFILE_TABS.find((tab) => tab === requested) ?? 'amigos'
  const labels: Record<ProfileTab, string> = {
    amigos: pending > 0 ? `Amigos (${pending})` : 'Amigos',
    publico: 'Lo que ven los demás',
    ajustes: 'Ajustes',
  }

  function handleTab(tab: ProfileTab): void {
    setParams(tab === 'amigos' ? {} : { tab }, { replace: true, preventScrollReset: true })
  }

  return (
    <div>
      <div className="rule-double mb-5">
        <h1 className="font-display text-[26px] font-extrabold leading-tight sm:text-4xl">
          Mi perfil
        </h1>
      </div>
      {profile ? (
        <Tabs
          label="Secciones del perfil"
          tabs={PROFILE_TABS.map((id) => ({ id, label: labels[id] }))}
          active={active}
          onChange={handleTab}
        >
          {active === 'amigos' && <FriendsTab profile={profile} friends={friends} />}
          {active === 'publico' && <PublicTab profile={profile} />}
          {active === 'ajustes' && <SettingsTab profile={profile} />}
        </Tabs>
      ) : isLoading ? (
        <SkeletonScreen label="Cargando el perfil…" className="max-w-2xl space-y-4">
          <Skeleton className="h-11" />
          <Skeleton className="h-64" />
        </SkeletonScreen>
      ) : (
        <ErrorState message={getSaveErrorMessage(error)} onRetry={() => void refetch()} />
      )}
    </div>
  )
}
