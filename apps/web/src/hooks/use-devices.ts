import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import {
  deviceService,
  type AssistantTokenResponse,
  type DeviceResponse,
  type PairingCodeResponse,
} from '@/services/device.service'

export const DEVICES_QUERY_KEY = 'devices'

export function useDevices() {
  return useQuery<DeviceResponse[], Error>({
    queryKey: [DEVICES_QUERY_KEY],
    queryFn: deviceService.listDevices,
  })
}

export function useGeneratePairingCode() {
  return useMutation<PairingCodeResponse, Error>({
    mutationFn: deviceService.generatePairingCode,
  })
}

export function useCreateAssistantToken() {
  const queryClient = useQueryClient()

  return useMutation<AssistantTokenResponse, Error, string>({
    mutationFn: (deviceName: string) => deviceService.createAssistantToken(deviceName),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: [DEVICES_QUERY_KEY] })
    },
  })
}

export function useRevokeDevice() {
  const queryClient = useQueryClient()

  return useMutation<void, Error, string>({
    mutationFn: (deviceId: string) => deviceService.revokeDevice(deviceId),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: [DEVICES_QUERY_KEY] })
    },
  })
}
