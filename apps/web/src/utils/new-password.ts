/** Las mismas reglas que aplica el servidor. Devuelve el error o `null` si vale. */
export function newPasswordError(password: string, repeated: string): string | null {
  if (password.length < 8) return 'La contraseña debe tener al menos 8 caracteres'
  if (password.length > 128) return 'La contraseña no puede superar los 128 caracteres'
  if (password !== repeated) return 'Las contraseñas no coinciden'
  return null
}
