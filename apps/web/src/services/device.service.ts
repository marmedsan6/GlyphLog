import { apiClient } from '@/lib/api-client'
import type { components } from '@/types/api'

export type PairingCodeResponse = components['schemas']['PairingCodeResponse']
export type DeviceResponse = components['schemas']['DeviceResponse']
export type AssistantTokenResponse = components['schemas']['ActivateDeviceResponse']
export type DeviceListResponse = components['schemas']['DeviceListResponse']

export const deviceService = {
  async generatePairingCode(): Promise<PairingCodeResponse> {
    const response = await apiClient.post<PairingCodeResponse>('/devices/pair')
    return response.data
  },

  async listDevices(): Promise<DeviceResponse[]> {
    const response = await apiClient.get<DeviceListResponse>('/devices/')
    return response.data.devices
  },

  /** Crea un token de asistente (MCP). El token solo se devuelve esta vez. */
  async createAssistantToken(deviceName: string): Promise<AssistantTokenResponse> {
    const body: components['schemas']['AssistantTokenRequest'] = { device_name: deviceName }
    const response = await apiClient.post<AssistantTokenResponse>('/devices/assistant', body)
    return response.data
  },

  async revokeDevice(deviceId: string): Promise<void> {
    await apiClient.delete(`/devices/${deviceId}`)
  },
}
