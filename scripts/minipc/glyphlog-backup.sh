#!/bin/bash
# Copia diaria de GlyphLog en el mini PC: base de datos e imágenes subidas, 14 días aquí y
# 60 en Google Drive, cifradas con rclone.
# pipefail: si pg_dump o tar fallan, el script falla aunque gzip termine bien.
# Se instala en /usr/local/bin y lo lanza el cron de las 3:00 (ver el documento de despliegue).
# Avisa a healthchecks.io si hay HC_BACKUP_URL en ~/.config/glyphlog/avisos.env.
set -euo pipefail
umask 077
DEST=${GLYPHLOG_BACKUP_DEST:-$HOME/backups}
# Remoto cifrado de rclone que guarda la segunda copia (ver el documento de despliegue).
REMOTE=${GLYPHLOG_BACKUP_REMOTE:-glyphlog-drive}
LOCAL_OK=
DRIVE_OK=
LIMPIEZA_MAL=
# Se lee la línea en vez de cargar el fichero: un error en él no puede impedir la copia.
AVISOS=${GLYPHLOG_AVISOS_ENV:-$HOME/.config/glyphlog/avisos.env}
HC_BACKUP_URL=
if [ -f "$AVISOS" ] && [ -r "$AVISOS" ]; then
  HC_BACKUP_URL=$(sed -n 's/^HC_BACKUP_URL=//p' "$AVISOS" | tail -n 1)
fi
mkdir -p "$DEST"
FILE="$DEST/glyphlog-$(date +%F).sql.gz"
UPLOADS="$DEST/glyphlog-uploads-$(date +%F).tar.gz"
TMP="$FILE.partial"
TMP_UPLOADS="$UPLOADS.partial"

# Un aviso que no sale no cambia el resultado de la copia. La URL no se escribe en el log.
avisar() {
  [ -n "$HC_BACKUP_URL" ] || return 0
  curl -fsS -m 15 --retry 3 -o /dev/null "$HC_BACKUP_URL${1:-}" > /dev/null 2>&1 ||
    echo "$(date -Is) backup AVISO: no se pudo avisar a healthchecks.io"
}

on_exit() {
  status=$?
  rm -f "$TMP" "$TMP_UPLOADS"
  if [ "$status" -ne 0 ] && [ -n "$LOCAL_OK" ]; then
    echo "$(date -Is) backup ERROR (código $status): la copia local está bien, pero Google Drive no se ha actualizado"
  elif [ "$status" -ne 0 ]; then
    echo "$(date -Is) backup ERROR (código $status): la copia de hoy no está completa; no se borran copias antiguas"
  fi
  # Sin la copia en Drive, o con copias caducadas sin borrar, también es un fallo aunque el
  # script termine con 0.
  if [ "$status" -eq 0 ] && [ -n "$DRIVE_OK" ] && [ -z "$LIMPIEZA_MAL" ]; then avisar; else avisar /fail; fi
}
trap on_exit EXIT

sudo docker exec glyphlog-postgres pg_dump -U glyphlog glyphlog | gzip > "$TMP"

# pg_dump escribe esta línea solo al terminar: sin ella el volcado está incompleto.
gzip -t "$TMP"
zcat "$TMP" | grep -c '^-- PostgreSQL database dump complete' > /dev/null
mv "$TMP" "$FILE"

# tar sale con 1 si alguien sube o borra una imagen mientras copia: el archivo sirve igual.
# Cualquier otro fallo lo detienen ese código o la comprobación de después.
sudo docker exec glyphlog-api tar --warning=no-file-changed --warning=no-file-removed \
  -C /app/uploads -czf - . > "$TMP_UPLOADS" || [ $? -eq 1 ]
tar -tzf "$TMP_UPLOADS" > /dev/null
mv "$TMP_UPLOADS" "$UPLOADS"

# La limpieza solo se ejecuta si las dos copias de hoy son válidas.
find "$DEST" -maxdepth 1 \( -name "glyphlog-*.sql.gz" -o -name "glyphlog-uploads-*.tar.gz" \) -mtime +14 -delete
# Las copias puntuales de antes de cada actualización llevan los mismos datos de usuarios:
# la política de privacidad promete borrarlas a los 60 días.
find "$DEST" -mindepth 1 -maxdepth 1 -type d -name 'pre-*' -mtime +60 -exec rm -rf {} + || {
  LIMPIEZA_MAL=1
  echo "$(date -Is) backup AVISO: no se pudieron borrar copias antiguas de $DEST"
}
if [ -d "$HOME/glyphlog-backups" ]; then
  find "$HOME/glyphlog-backups" -maxdepth 1 -type f \( -name '*.dump' -o -name '*.tgz' \) -mtime +60 -delete || {
    LIMPIEZA_MAL=1
    echo "$(date -Is) backup AVISO: no se pudieron borrar copias antiguas de $HOME/glyphlog-backups"
  }
fi
echo "$(date -Is) backup OK: $FILE ($(du -h "$FILE" | cut -f1)) e imágenes $UPLOADS ($(du -h "$UPLOADS" | cut -f1))"
LOCAL_OK=1

if ! rclone listremotes 2>/dev/null | grep -qx "$REMOTE:"; then
  echo "$(date -Is) backup AVISO: no existe el remoto $REMOTE; la copia solo está en esta máquina"
  exit 0
fi
# Sube todo lo local que falte: si una noche falla, la siguiente lo recupera.
rclone copy "$DEST" "$REMOTE:" --max-depth 1 \
  --include "/glyphlog-*.sql.gz" --include "/glyphlog-uploads-*.tar.gz"
rclone delete "$REMOTE:" --min-age 60d
echo "$(date -Is) backup OK en Google Drive"
DRIVE_OK=1
