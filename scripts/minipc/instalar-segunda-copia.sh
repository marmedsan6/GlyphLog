#!/bin/bash
# Monta en OTRO PC la segunda copia de GlyphLog: un temporizador de usuario que cada día trae
# de pod02 las copias de la base y de las imágenes. Se ejecuta una vez, en ese PC:
#   ssh mariobox@100.111.70.19 cat backups/instalar-segunda-copia.sh | bash
# Necesita que ese PC entre en pod02 por SSH sin pedir contraseña, y rsync.
set -euo pipefail

instalar() {
  command -v rsync >/dev/null || { echo "Falta rsync: instálalo y repite." >&2; exit 1; }
  local guion="$HOME/.local/bin/glyphlog-segunda-copia" unidades="$HOME/.config/systemd/user"
  mkdir -p "$(dirname "$guion")" "$unidades"

  cat > "$guion" <<'GUION'
#!/bin/bash
# Trae las copias de GlyphLog desde pod02. Solo añade: borrar algo allí no lo borra aquí.
set -Eeuo pipefail
umask 077
ORIGEN=${GLYPHLOG_COPIA_ORIGEN:-mariobox@100.111.70.19:backups/}
DEST=${GLYPHLOG_COPIA_DESTINO:-$HOME/backups/pod02-glyphlog}
DIAS=60
MINIMO=14

fallo() {
  echo "Segunda copia de GlyphLog: ERROR: $1" >&2
  if command -v notify-send >/dev/null; then
    notify-send -u critical "La copia de GlyphLog ha fallado" "$1" || true
  fi
  exit 1
}

mkdir -p "$DEST"
chmod 700 "$DEST"
rsync -a --chmod=D700,F600 -e "ssh -o BatchMode=yes -o ConnectTimeout=20" \
  --include='glyphlog-*.sql.gz' --include='glyphlog-uploads-*.tar.gz' --exclude='*' \
  "$ORIGEN" "$DEST/" || fallo "no se ha podido traer de pod02"

shopt -s nullglob
for tipo in 'glyphlog-20*.sql.gz' 'glyphlog-uploads-20*.tar.gz'; do
  # Los nombres llevan la fecha, así que el orden alfabético es el cronológico.
  copias=("$DEST"/$tipo)
  [ ${#copias[@]} -gt 0 ] || fallo "no hay ninguna copia $tipo"
  ultima=${copias[-1]}
  gzip -t "$ultima" || fallo "$(basename "$ultima") está dañada"
  case $ultima in
    *.tar.gz) tar -tzf "$ultima" >/dev/null || fallo "$(basename "$ultima") está dañada" ;;
    *) zcat "$ultima" | grep -c '^-- PostgreSQL database dump complete' >/dev/null ||
         fallo "$(basename "$ultima") está incompleta" ;;
  esac
  [ -n "$(find "$ultima" -mtime -2)" ] || fallo "la última copia es antigua: $(basename "$ultima")"
  for ((i = 0; i < ${#copias[@]} - MINIMO; i++)); do
    if [ -n "$(find "${copias[i]}" -mtime +$DIAS)" ]; then rm -- "${copias[i]}"; fi
  done
  echo "Copia correcta: $ultima"
done
GUION
  chmod 700 "$guion"

  cat > "$unidades/glyphlog-segunda-copia.service" <<'UNIDAD'
[Unit]
Description=Segunda copia de seguridad de GlyphLog (desde pod02)
StartLimitIntervalSec=1h
StartLimitBurst=4

[Service]
Type=oneshot
ExecStart=%h/.local/bin/glyphlog-segunda-copia
# Al encender, la red o Tailscale pueden tardar.
Restart=on-failure
RestartSec=10min
UNIDAD

  cat > "$unidades/glyphlog-segunda-copia.timer" <<'UNIDAD'
[Unit]
Description=Cada día, la segunda copia de GlyphLog

[Timer]
OnCalendar=*-*-* 06:00:00
Persistent=true

[Install]
WantedBy=timers.target
UNIDAD

  systemctl --user daemon-reload
  systemctl --user enable --now glyphlog-segunda-copia.timer
  if systemctl --user start glyphlog-segunda-copia.service; then
    echo "Listo. Copias en $HOME/backups/pod02-glyphlog:"
    ls -l "$HOME/backups/pod02-glyphlog"
  else
    journalctl --user -u glyphlog-segunda-copia.service -n 15 --no-pager
    echo "La primera copia ha fallado: mira las líneas de arriba." >&2
    exit 1
  fi
}

instalar < /dev/null
