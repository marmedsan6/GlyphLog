/**
 * Hook de canales de YouTube guardados.
 *
 * Wrapper fino sobre el store global `useYoutubeChannelsStore`: todas las
 * llamadas a este hook comparten el mismo estado (antes cada instancia tenía
 * su propio useState y no se sincronizaban entre componentes).
 */

import { useYoutubeChannelsStore, MAX_YOUTUBE_CHANNELS } from '@/stores/youtube-channels.store'

export function useYoutubeChannels() {
  const channels = useYoutubeChannelsStore((s) => s.channels)
  const addChannel = useYoutubeChannelsStore((s) => s.addChannel)
  const removeChannel = useYoutubeChannelsStore((s) => s.removeChannel)
  const clearChannels = useYoutubeChannelsStore((s) => s.clearChannels)

  return {
    channels,
    addChannel,
    removeChannel,
    clearChannels,
    maxChannels: MAX_YOUTUBE_CHANNELS,
    canAddMore: channels.length < MAX_YOUTUBE_CHANNELS,
  }
}
