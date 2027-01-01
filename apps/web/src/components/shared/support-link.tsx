import { Link } from 'react-router-dom'
import { getSupportProviders } from '@/lib/support'

export function SupportLink({ className }: { className?: string }) {
  if (!getSupportProviders().length) return null

  return (
    <Link to="/support" className={className}>
      Apoyar GlyphLog
    </Link>
  )
}
