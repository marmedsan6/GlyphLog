#!/bin/bash
# Prueba glyphlog-backup.sh y glyphlog-vigia.sh con sudo, curl y rclone falsos en un HOME
# temporal: no toca Docker, la red ni las copias reales.
#   bash scripts/minipc/test-glyphlog-avisos.sh
set -uo pipefail
AQUI=$(cd "$(dirname "$0")" && pwd)
# Sin directorio temporal, las rutas de abajo apuntarían a /bin y /home reales.
TMP=$(mktemp -d) || exit 1
trap 'rm -rf "$TMP"' EXIT
mkdir "$TMP/bin"
FALLOS=0

cat > "$TMP/bin/sudo" <<'FAKE'
#!/bin/bash
case "$*" in
  *pg_isready*) exit "${F_DB:-0}" ;;
  *pg_dump*) [ -z "${F_DUMP:-}" ] || exit 1; echo '-- PostgreSQL database dump complete' ;;
  *tar*) tar -C "$HOME" -czf - --files-from /dev/null ;;
  *) exit 99 ;;
esac
FAKE
cat > "$TMP/bin/curl" <<'FAKE'
#!/bin/bash
url=${!#}
case "$url" in
  https://hc.example/*) echo "$*" >> "$HOME/avisos.log"; exit "${F_PING:-0}" ;;
  */api/v1/users/me) printf '%s' "${F_API:-401}" ;;
  *) printf '%s' "${F_WEB:-200}"; exit "${F_CORTE:-0}" ;;
esac
FAKE
cat > "$TMP/bin/rclone" <<'FAKE'
#!/bin/bash
case "$1" in
  listremotes) [ -n "${F_SIN_REMOTO:-}" ] || echo 'glyphlog-drive:' ;;
  copy) exit "${F_DRIVE:-0}" ;;
esac
FAKE
chmod +x "$TMP"/bin/*

preparar() {
  rm -rf "$TMP/home"
  mkdir -p "$TMP/home/.config/glyphlog"
  printf 'HC_WEB_URL=https://hc.example/web\nHC_BACKUP_URL=https://hc.example/copia\n' \
    > "$TMP/home/.config/glyphlog/avisos.env"
  : > "$TMP/home/avisos.log"
}

# ejecutar <script> [VARIABLE=valor…]
ejecutar() {
  local script=$1
  shift
  env -i PATH="$TMP/bin:$PATH" HOME="$TMP/home" GLYPHLOG_VIGIA_PAUSA=0 "$@" \
    bash "$AQUI/$script" > "$TMP/home/salida.log" 2>&1
  CODIGO=$?
}

comprueba() {
  local nombre=$1
  shift
  if "$@"; then echo "ok    $nombre"; else echo "FALLA $nombre"; FALLOS=$((FALLOS + 1)); fi
}
aviso_ok() { grep -q "https://hc.example/$1\$" "$TMP/home/avisos.log" && ! grep -q /fail "$TMP/home/avisos.log"; }
aviso_fallo() { grep -q "https://hc.example/$1/fail\$" "$TMP/home/avisos.log"; }
sin_avisos() { [ ! -s "$TMP/home/avisos.log" ]; }
salio() { [ "$CODIGO" -eq "$1" ]; }
log_sin_url() { ! grep -q hc.example "$TMP/home/salida.log"; }

preparar; ejecutar glyphlog-vigia.sh
comprueba 'vigía: todo bien avisa' aviso_ok web
for caso in F_WEB=502 F_API=502 F_DB=2 F_CORTE=18; do
  preparar; ejecutar glyphlog-vigia.sh "$caso"
  comprueba "vigía: $caso avisa del fallo" aviso_fallo web
  comprueba "vigía: $caso sale con 1" salio 1
done
preparar; rm "$TMP/home/.config/glyphlog/avisos.env"; ejecutar glyphlog-vigia.sh
comprueba 'vigía: sin fichero no avisa' sin_avisos
comprueba 'vigía: sin fichero sale con 0' salio 0
preparar; ejecutar glyphlog-vigia.sh F_PING=22
comprueba 'vigía: aviso caído no rompe' salio 0
comprueba 'vigía: el log no lleva la URL' log_sin_url

preparar; ejecutar glyphlog-backup.sh
comprueba 'copia: todo bien avisa' aviso_ok copia
for caso in F_DUMP=1 F_DRIVE=1 F_SIN_REMOTO=1; do
  preparar; ejecutar glyphlog-backup.sh "$caso"
  comprueba "copia: $caso avisa del fallo" aviso_fallo copia
done
preparar; rm "$TMP/home/.config/glyphlog/avisos.env"; ejecutar glyphlog-backup.sh
comprueba 'copia: sin fichero no avisa' sin_avisos
comprueba 'copia: sin fichero sale con 0' salio 0
preparar; ejecutar glyphlog-backup.sh F_PING=22
comprueba 'copia: aviso caído no rompe' salio 0
comprueba 'copia: el log no lleva la URL' log_sin_url

preparar
mkdir -p "$TMP/home/backups/pre-vieja" "$TMP/home/backups/pre-nueva" "$TMP/home/glyphlog-backups"
touch "$TMP/home/backups/pre-vieja/base.dump" "$TMP/home/glyphlog-backups/"{vieja.dump,vieja.tgz,nueva.dump,env.production.vieja}
touch -d '70 days ago' "$TMP/home/backups/pre-vieja" \
  "$TMP/home/glyphlog-backups/"{vieja.dump,vieja.tgz,env.production.vieja}
ejecutar glyphlog-backup.sh
comprueba 'limpieza: borra las viejas' test ! -e "$TMP/home/backups/pre-vieja" -a ! -e "$TMP/home/glyphlog-backups/vieja.dump" -a ! -e "$TMP/home/glyphlog-backups/vieja.tgz"
comprueba 'limpieza: conserva las recientes' test -d "$TMP/home/backups/pre-nueva" -a -e "$TMP/home/glyphlog-backups/nueva.dump"
comprueba 'limpieza: no toca otros ficheros' test -e "$TMP/home/glyphlog-backups/env.production.vieja"

preparar
mkdir "$TMP/home/glyphlog-backups"
touch -d '70 days ago' "$TMP/home/glyphlog-backups/vieja.dump"
chmod a-w "$TMP/home/glyphlog-backups"
ejecutar glyphlog-backup.sh
chmod u+w "$TMP/home/glyphlog-backups"
comprueba 'limpieza: si no puede borrar, avisa del fallo' aviso_fallo copia

preparar; chmod 000 "$TMP/home/.config/glyphlog/avisos.env"; ejecutar glyphlog-backup.sh
comprueba 'copia: avisos.env ilegible no la impide' salio 0
comprueba 'copia: avisos.env ilegible no avisa' sin_avisos
chmod 600 "$TMP/home/.config/glyphlog/avisos.env"

preparar; ejecutar glyphlog-backup.sh GLYPHLOG_AVISOS_ENV="$TMP/home/.config"
comprueba 'copia: avisos.env que es un directorio no la impide' salio 0

echo
[ "$FALLOS" -eq 0 ] && echo 'Todo bien.' || echo "$FALLOS comprobaciones fallan."
[ "$FALLOS" -eq 0 ]
