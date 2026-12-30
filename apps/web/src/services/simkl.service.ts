import { apiClient } from '@/lib/api-client'
import type { components } from '@/types/api'

export type SimklStatus = components['schemas']['SimklStatus']
export type SimklPreview = components['schemas']['SimklPreview']
export type SimklConflict = components['schemas']['SimklConflict']
export type SimklState = components['schemas']['SimklState']
export type SimklImportResult = components['schemas']['SimklImportResult']

export interface SimklCallback {
  code: string
  state: string
  iss: string
}

export const simklService = {
  async status(): Promise<SimklStatus> {
    return (await apiClient.get<SimklStatus>('/integrations/simkl')).data
  },

  /** Devuelve la página de Simkl donde la persona inicia sesión y da permiso. */
  async authorize(): Promise<string> {
    const response = await apiClient.post<components['schemas']['SimklAuthorizeResponse']>(
      '/integrations/simkl/authorize'
    )
    return response.data.authorize_url
  },

  async finish(callback: SimklCallback): Promise<SimklStatus> {
    return (await apiClient.post<SimklStatus>('/integrations/simkl/callback', callback)).data
  },

  async setSendChanges(sendChanges: boolean): Promise<SimklStatus> {
    const body = { send_changes: sendChanges }
    return (await apiClient.patch<SimklStatus>('/integrations/simkl', body)).data
  },

  async preview(): Promise<SimklPreview> {
    return (await apiClient.post<SimklPreview>('/integrations/simkl/preview')).data
  },

  /** En los choques gana GlyphLog, salvo en las entradas que se indiquen. */
  async importList(useSimkl: string[]): Promise<SimklImportResult> {
    const body = { use_simkl: useSimkl }
    return (await apiClient.post<SimklImportResult>('/integrations/simkl/import', body)).data
  },

  async disconnect(): Promise<void> {
    await apiClient.delete('/integrations/simkl')
  },
}
