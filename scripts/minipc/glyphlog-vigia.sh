#!/bin/bash
# Vigía de GlyphLog en el mini PC, cada 5 minutos por cron. Si todo responde, avisa a
# healthchecks.io de que sigue vivo; si algo falla, lo dice. Si pod02 se apaga o se queda
# sin red no llega nada, y healthchecks.io avisa por esa ausencia.
# Sin HC_WEB_URL en ~/.config/glyphlog/avisos.env no hace nada.
set -uo pipefail
AVISOS=${GLYPHLOG_AVISOS_ENV:-$HOME/.config/glyphlog/avisos.env}
SITE=${GLYPHLOG_SITE:-https://glyphlog.qzz.io}
PAUSA=${GLYPHLOG_VIGIA_PAUSA:-20}

HC_WEB_URL=
if [ -f "$AVISOS" ] && [ -r "$AVISOS" ]; then
  HC_WEB_URL=$(sed -n 's/^HC_WEB_URL=//p' "$AVISOS" | tail -n 1)
fi
[ -n "$HC_WEB_URL" ] || exit 0

responde() {
  local ruta=$1 esperado=$2 codigo salida=0
  # Si curl no conecta, escribe 000 como código. Una respuesta cortada a medias trae el
  # código bueno y solo se nota en la salida de curl.
  codigo=$(curl -s -m 15 -o /dev/null -w '%{http_code}' "$SITE$ruta") || salida=$?
  [ "$salida" -eq 0 ] && [ "$codigo" = "$esperado" ] && return 0
  FALLO="$SITE$ruta responde $codigo (curl $salida) y se esperaba $esperado"
  return 1
}

comprobar() {
  responde / 200 || return 1
  # /health lo contesta nginx aunque la API esté caída; este 401 solo lo da la API.
  responde /api/v1/users/me 401 || return 1
  sudo -n docker exec glyphlog-postgres pg_isready -q -U glyphlog > /dev/null 2>&1 && return 0
  FALLO="la base de datos no responde"
  return 1
}

avisar() {
  curl -fsS -m 15 --retry 3 -o /dev/null "$@" > /dev/null 2>&1 ||
    echo "$(date -Is) vigía AVISO: no se pudo avisar a healthchecks.io"
}

# Tres intentos: un corte de segundos o un reinicio al desplegar no merece un correo.
for intento in 1 2 3; do
  if comprobar; then
    avisar "$HC_WEB_URL"
    exit 0
  fi
  [ "$intento" -eq 3 ] || sleep "$PAUSA"
done
echo "$(date -Is) vigía ERROR: $FALLO"
avisar --data-raw "$FALLO" "$HC_WEB_URL/fail"
exit 1
