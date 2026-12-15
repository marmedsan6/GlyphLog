import { apiClient } from '@/lib/api-client'

export interface PairingCodeResponse {
  pairing_code: string
  expires_in: number
}

export interface DeviceResponse {
  id: string
  device_name: string
  last_used_at: string | null
  is_revoked: boolean
  expires_at: string
  created_at: string
  /** 'companion' (extensión) o 'assistant' (token MCP para el chat del usuario). */
  scope?: 'companion' | 'assistant'
}

export interface AssistantTokenResponse {
  device_token: string
  device_id: string
  device_name: string
}

export interface DeviceListResponse {
  devices: DeviceResponse[]
}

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
    const response = await apiClient.post<AssistantTokenResponse>('/devices/assistant', {
      device_name: deviceName,
    })
    return response.data
  },

  async revokeDevice(deviceId: string): Promise<void> {
    await apiClient.delete(`/devices/${deviceId}`)
  },
}
