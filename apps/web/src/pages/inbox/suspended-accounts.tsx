import { Button } from '@/components/ui/button'
import { useLiftSuspension } from '@/hooks/useInbox'
import { toast } from '@/hooks/use-toast'
import type { SuspendedAccount } from '@/services/feedback.service'
import { getSaveErrorMessage } from '@/utils/api-errors'
import { relativeDate } from '@/utils/relative-date'

export function SuspendedAccounts({ accounts }: { accounts: SuspendedAccount[] }) {
  const lift = useLiftSuspension()

  return (
    <section className="mt-7">
      <h2 className="mb-1 font-display text-lg font-extrabold">Cuentas suspendidas</h2>
      <ul className="divide-y divide-border">
        {accounts.map((account) => {
          const name = account.username ?? 'Sin nombre de usuario'
          return (
            <li key={account.user_id} className="flex items-center justify-between gap-3 py-2">
              <span className="min-w-0">
                <span className="block truncate text-sm font-semibold">{name}</span>
                <span className="block text-[13px] text-muted-foreground">
                  {relativeDate(account.suspended_at)}
                </span>
              </span>
              <Button
                type="button"
                variant="outline"
                className="h-11 shrink-0"
                disabled={lift.isPending}
                aria-label={`Quitar la suspensión a ${name}`}
                onClick={() =>
                  lift.mutate(account.user_id, {
                    onSuccess: () => toast({ title: `${name} ya puede participar` }),
                    onError: (error) =>
                      toast({
                        variant: 'destructive',
                        title: 'No se ha podido quitar la suspensión',
                        description: getSaveErrorMessage(error),
                      }),
                  })
                }
              >
                Quitar suspensión
              </Button>
            </li>
          )
        })}
      </ul>
    </section>
  )
}
