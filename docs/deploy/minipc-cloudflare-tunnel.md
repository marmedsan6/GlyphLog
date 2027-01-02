# Despliegue en el mini PC (pod02) con Cloudflare Tunnel

Migración de la producción desde la VPS de Oracle (caída) al mini PC
(`pod02`, `100.111.70.19` en Tailscale) **sin abrir ningún puerto en el
router**: Cloudflare Tunnel (`cloudflared`) inicia una conexión saliente desde
pod02 y publica `https://glyphlog.qzz.io` apuntando al nginx local.

```
Internet → Cloudflare (TLS, dominio qzz.io) → cloudflared en pod02
         → 127.0.0.1:8880 (nginx, solo loopback) → api:8000 / mcp:8787 (red docker interna)
```

- La base de datos **no** expone puertos (solo red interna del compose).
- El único puerto del host es `127.0.0.1:8880` (nginx); no es alcanzable desde
  fuera salvo por el túnel autenticado de Cloudflare.
- `.env.production` con permisos `600`, nunca en git.

## 1. Crear el túnel en Cloudflare

1. Entra en [dash.cloudflare.com](https://dash.cloudflare.com) → **Zero Trust
   → Networks → Tunnels → Create a tunnel** → tipo **Cloudflared** → nombre
   `glyphlog-pod02`.
2. Copia el **token** que muestra el panel (se usa una sola vez, en pod02).
3. En la pestaña **Public Hostname** del túnel, añade:
   - Hostname: `glyphlog.qzz.io` → Service: `http://127.0.0.1:8880`
   - (Opcional) `www.glyphlog.qzz.io` igual.
4. Guarda. Cloudflare crea el CNAME `<tunnel-id>.cfargotunnel.com` para el
   hostname; el tráfico de `glyphlog.qzz.io` irá al conector de pod02.

## 2. Conector en pod02

`cloudflared` ya está instalado (`/usr/local/bin/cloudflared`). Falta el token:

```bash
# En pod02 (como mariobox con sudo). Pega el token del panel cuando se pida:
sudo mkdir -p /etc/cloudflared && sudo chmod 700 /etc/cloudflared
sudo tee /etc/cloudflared/token > /dev/null    # pega el token y Ctrl-D
sudo chmod 600 /etc/cloudflared/token

# Servicio systemd (ya instalado en pod02; arranca solo cuando exista el token)
sudo systemctl enable --now cloudflared
sudo systemctl status cloudflared
```

El unit ejecuta `/usr/local/bin/cloudflared-tunnel.sh`, que espera a que
exista `/etc/cloudflared/token` y luego corre
`cloudflared tunnel run --token "$(cat /etc/cloudflared/token)"`.

## 3. Aplicación en pod02

```bash
cd ~/glyphlog-prod          # copia del repo (rama feat/agent-access-mcp-cli o main tras mergear)

# .env.production NUEVO (la VPS está caída y no hay backup de secretos):
# genera SECRET_KEY y POSTGRES_PASSWORD nuevos; deja vacías las claves externas
# (IGDB, YouTube, Google, Bedrock) y añádelas después desde tus cuentas.
# Permisos 600, nunca en git.

# La API y las migraciones comparten imagen. Solo sustituye la API si la migración termina bien.
sudo docker compose --env-file .env.production -f docker-compose.minipc.yml build && \
  sudo docker compose --env-file .env.production -f docker-compose.minipc.yml --profile migrations run --rm migrations && \
  sudo docker compose --env-file .env.production -f docker-compose.minipc.yml up -d
```

Servicios: `postgres` (interno), `api` (interno), `mcp` (interno),
`web` (nginx en `127.0.0.1:8880`). El MCP queda en
`https://glyphlog.qzz.io/mcp` (auth: `Authorization: Bearer <jwt>`).

## 4. Verificación

```bash
# Local (dentro de pod02)
curl -s http://127.0.0.1:8880/health                 # OK
curl -s http://127.0.0.1:8880/api/v1/entries/         # 401 esperado
curl -s -X POST http://127.0.0.1:8880/mcp -H 'Content-Type: application/json' \
  -H 'Accept: application/json, text/event-stream' \
  -d '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"check","version":"0"}}}'

# Público (desde cualquier máquina, cuando el túnel esté arriba)
curl -s https://glyphlog.qzz.io/health
curl -s https://glyphlog.qzz.io/api/v1/entries/       # 401 esperado
```

## 5. Datos

La VPS de Oracle está caída y no hay backup externo: la base de datos se crea
nueva (migraciones) y los usuarios vuelven a iniciar sesión (el `SECRET_KEY`
nuevo invalida los JWT anteriores). Si aparece un export (MAL, etc.), se
reimporta desde la web (`/import`).

## 6. Seguridad

Estado verificado en pod02 (dic 2026):

- **Cero puertos entrantes en el router**: solo sale la conexión de
  `cloudflared`. El único puerto público del host es el 22 (SSH).
- **SSH endurecido**: `/etc/ssh/sshd_config.d/00-glyphlog-hardening.conf`
  (`PasswordAuthentication no`, `PermitRootLogin no`, `MaxAuthTries 3`) +
  `fail2ban` activo + `ufw` activo. Acceso solo por llave.
- Postgres sin `ports`; API y MCP solo accesibles dentro de la red docker;
  nginx solo en `127.0.0.1:8880`.
- `.env.production` en `600`, fuera de git; token del túnel en
  `/etc/cloudflared/token` (root, `600`).
- HTTPS terminado en Cloudflare; HSTS y cabeceras de hardening en nginx.
- Rate limit de login/registro en la API; auth del MCP = JWT de la API
  (mismos roles y permisos que la web).
- Rotación de logs en todos los contenedores (`max-size 10m`, `max-file 3`).
- **Backup diario** (cron 3:00, hora del servidor, en UTC):
  [`scripts/minipc/glyphlog-backup.sh`](../../scripts/minipc/glyphlog-backup.sh),
  instalado en `/usr/local/bin`, deja en `~/backups/` la base
  (`glyphlog-YYYY-MM-DD.sql.gz`) y las imágenes subidas
  (`glyphlog-uploads-YYYY-MM-DD.tar.gz`), con retención de 14 días.
- **Segunda copia fuera de la máquina**: el mismo script sube los ficheros a
  Google Drive (cuenta de las copias) con `rclone` (`sudo apt install rclone`),
  cifrados, y los conserva allí 60 días. Si el remoto no existe o la subida
  falla, queda anotado en `~/backups/backup.log`. Se monta una vez:
  1. En [Google Cloud Console](https://console.cloud.google.com), con esa cuenta:
     activa la API de Google Drive, configura la pantalla de consentimiento como
     externa, **publícala** (en pruebas, el permiso caduca a la semana) y crea un
     cliente OAuth de tipo «App de escritorio».
  2. En pod02, `rclone config`: un remoto `glyphlog-gdrive` de tipo `drive`, con
     ese cliente y el ámbito `drive.file` (solo ve lo que él mismo sube), y otro
     `glyphlog-drive` de tipo `crypt` sobre `glyphlog-gdrive:GlyphLog-copias`,
     con `filename_encryption = off` y una contraseña guardada **también fuera de
     pod02**: sin ella las copias no se pueden leer.
- **Recuperar desde Drive** en otra máquina: monta los dos remotos con el mismo
  cliente OAuth y la misma contraseña, y `rclone copy glyphlog-drive: restaurar/`.
- **Restaurar**: la base, con la API parada y en una base vacía, con
  `zcat glyphlog-FECHA.sql.gz | sudo docker exec -i glyphlog-postgres psql -U glyphlog -d BASE_VACIA -v ON_ERROR_STOP=1`;
  las imágenes, con la API arrancada, con
  `sudo docker exec -i glyphlog-api tar -C /app/uploads -xzf - < glyphlog-uploads-FECHA.tar.gz`.

### Avisos de caída y de copia fallida

[healthchecks.io](https://healthchecks.io) manda un correo cuando un check recibe
un fallo o deja de recibir pings. Vive fuera de casa, así que también avisa si
pod02 se apaga o se queda sin red.

| Check | Variable | Horario en healthchecks.io | Gracia |
| --- | --- | --- | --- |
| Web | `HC_WEB_URL` | periodo de 5 minutos | 10 minutos |
| Copia | `HC_BACKUP_URL` | cron `0 3 * * *`, UTC | 2 horas |

1. Crea los dos checks y guarda sus URL de ping en
   `~/.config/glyphlog/avisos.env` (permisos `600`, sin comillas):

   ```text
   HC_WEB_URL=https://hc-ping.com/…
   HC_BACKUP_URL=https://hc-ping.com/…
   ```

2. Instala los dos scripts:

   ```bash
   sudo install -m 755 scripts/minipc/glyphlog-{backup,vigia}.sh /usr/local/bin/
   ```

3. Edita el crontab del usuario con `crontab -e` (la hora del servidor es UTC) y
   deja estas dos líneas. La de la copia ya existe; la del vigía es nueva:

   ```text
   0 3 * * * /usr/local/bin/glyphlog-backup.sh >> ~/backups/backup.log 2>&1
   */5 * * * * /usr/local/bin/glyphlog-vigia.sh >> ~/backups/vigia.log 2>&1
   ```

El vigía comprueba la web, la API y la base de datos. La copia solo cuenta como
buena si también ha llegado a Google Drive. Sin `avisos.env` no se avisa de nada.
La copia nocturna borra además las copias puntuales de antes de cada
actualización con más de 60 días. Los scripts se prueban sin tocar nada real con
`bash scripts/minipc/test-glyphlog-avisos.sh`.

Recomendaciones opcionales (capa extra):

- **Cloudflare Access** (Zero Trust) delante de `/mcp` y `/api/v1/auth/*`:
  exige login (OTP por email o SSO) antes de llegar al túnel.
- Mantener el sistema actualizado (`unattended-upgrades`) y reconstruir las
  imágenes periódicamente (`docker compose pull && up -d --build`).
- Alertas de "tunnel health" en el panel de Cloudflare (Configure alerts), además
  del vigía.

## 7. Donaciones

La web admite un enlace a Ko-fi y otro a GitHub Sponsors; por ahora solo se usa Ko-fi
([ADR-043](../../memory-bank/decisions.md#adr-043)). Las dos direcciones se fijan al compilar, así que
cambiarlas obliga a reconstruir el servicio `web`.

1. Rellena en `.env.production` la dirección de Ko-fi. La de GitHub, vacía, no se enseña:

   ```text
   VITE_SUPPORT_KOFI_URL=https://ko-fi.com/elgatomista
   VITE_SUPPORT_GITHUB_URL=
   ```

2. Reconstruye y levanta solo la web:

   ```bash
   sudo docker compose --env-file .env.production -f docker-compose.minipc.yml up -d --build web
   ```

3. Comprueba `/support` en local (`http://127.0.0.1:8880/support`) y por el túnel
   (`https://glyphlog.qzz.io/support`): tiene que salir la página, con sus enlaces, y el enlace de donar
   en el pie de la portada.

Con las dos variables vacías no aparece ningún enlace y `/support` no existe: no se puede activar sin
recompilar. No hay webhooks ni tablas nuevas, así que la base y las migraciones no se tocan.

## 8. Turnstile en registro, recuperación y acceso

Configura las dos claves del mismo widget en `.env.production`. La API lee
`TURNSTILE_SECRET_KEY` al arrancar. La web incorpora `VITE_TURNSTILE_SITE_KEY` al compilar,
así que hay que recompilar la web al cambiar la clave pública. El secreto solo va en la API.
`TURNSTILE_HOSTNAME` es el nombre de la web sin protocolo, puerto ni ruta. Si falta o está
vacío se usa `glyphlog.qzz.io`. Autoriza ese dominio también en el widget de Cloudflare.

- Con ambas claves, la API exige una prueba válida para el dominio y la acción `register`.
  Si Cloudflare no responde, se rechaza el registro.
- Con solo el secreto, la web no muestra el widget y la API rechaza el registro con contraseña.
- Con solo la clave pública, la web muestra el widget pero la API acepta altas sin comprobarlo.
- Sin claves, el registro queda sin captcha. La API avisa al arrancar siempre que falta el secreto.

Usa las acciones `register`, `recover` y `login`. El acceso solo pide la prueba tras tres fallos
en quince minutos.

## 9. Correo de cuenta

El servicio API recibe las variables mediante `env_file`. Configura juntas las seis en `.env.production`.
Sin ellas nadie puede recuperar su cuenta: el enlace por correo es la única vía.
Recrea la API tras cambiarlas. Ninguna se incorpora a la web.

| Variable | Configuración |
|---|---|
| `SMTP_HOST` | Servidor de Gmail, `smtp.gmail.com` |
| `SMTP_PORT` | `465` para TLS desde la conexión o `587` para STARTTLS obligatorio |
| `SMTP_USERNAME` | Dirección de la cuenta remitente |
| `SMTP_PASSWORD` | Contraseña de aplicación de esa cuenta, solo en el servidor |
| `MAIL_FROM` | Dirección autorizada, sin nombre ni ángulos. El nombre visible es GlyphLog |
| `PUBLIC_WEB_URL` | Origen HTTPS público sin ruta, por ejemplo `https://glyphlog.qzz.io` |

Con las seis vacías, la API arranca y las rutas de correo responden 503. Con configuración incompleta
o formato incorrecto, el arranque identifica la variable. La conexión y las credenciales se comprueban al
enviar. Un 202 acepta la solicitud, no garantiza la entrega. Los fallos SMTP dejan un aviso sin datos
personales. Cada intento reservado cuenta para los topes de la ADR-046: 400 correos en 24 horas entre
todos y tres por cuenta, tipo y hora. No hay reenvío automático. El enlace más reciente de cada tipo sustituye al anterior.

La migración 0014 añade la verificación y las tablas de enlaces y cuotas. Revertirla elimina esa
información y deja sin efecto los enlaces emitidos. Se mantienen los accesos por contraseña y Google.

## Rollback

Para volver a la versión anterior a la 1.2.4, cambia solo las imágenes de `api` y `web` y deja la base de
datos en la migración 0015: la API anterior funciona con ella. No lances la imagen anterior con
`--migrate`, que falla con `VersionMissing(15)`, ni uses `--migrate-revert`, que borra comentarios,
amigos, bloqueos y denuncias.

Si la VPS de Oracle revive: `docker compose -f docker-compose.prod.yml up -d`
allí y se re-apunta el túnel de Cloudflare al túnel antiguo. El volumen
`postgres_data` de pod02 se conserva mientras no se haga `down -v`.
