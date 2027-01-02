export const PROFILE_TABS = ['amigos', 'publico', 'ajustes'] as const
export type ProfileTab = (typeof PROFILE_TABS)[number]

/** El correo, las sesiones, Google, Simkl y los dispositivos están en esta pestaña del perfil. */
export const PROFILE_SETTINGS_PATH = '/profile?tab=ajustes'
