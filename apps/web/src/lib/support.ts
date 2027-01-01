import { env } from '@/lib/env'

export function getSupportProviders() {
  return [
    { name: 'Ko-fi', url: env.supportKofiUrl },
    { name: 'GitHub Sponsors', url: env.supportGithubUrl, note: 'Necesitas una cuenta de GitHub.' },
  ].filter(({ url }) => url)
}
