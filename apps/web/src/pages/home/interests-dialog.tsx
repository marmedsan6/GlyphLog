import { SlidersHorizontal } from 'lucide-react'
import { InterestSwitches } from '@/components/shared/interest-switches'
import { Button } from '@/components/ui/button'
import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogTitle,
  DialogTrigger,
} from '@/components/ui/dialog'

export function InterestsDialog() {
  return (
    <Dialog>
      <DialogTrigger asChild>
        <Button type="button" variant="outline" className="h-11">
          <SlidersHorizontal aria-hidden="true" />
          Elegir qué me interesa
        </Button>
      </DialogTrigger>
      <DialogContent
        aria-describedby={undefined}
        className="max-h-[calc(100dvh-2rem)] w-[calc(100vw-2rem)] max-w-sm gap-0 overflow-y-auto p-5"
      >
        <DialogTitle className="mb-2 font-display text-xl font-extrabold tracking-normal">
          ¿Qué te interesa?
        </DialogTitle>
        <InterestSwitches />
        <div className="mt-4 flex justify-end">
          <DialogClose asChild>
            <Button type="button" className="h-11">
              Listo
            </Button>
          </DialogClose>
        </div>
      </DialogContent>
    </Dialog>
  )
}
