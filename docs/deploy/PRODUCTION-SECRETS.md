# Secrets de producción

El workflow [`deploy-production.yml`](../../.github/workflows/deploy-production.yml)
usa el entorno protegido `production` de GitHub Actions. Los valores se
transfieren por SSH y se escriben de forma atómica en `.env.production` con
permisos `600`; nunca se imprimen en los logs.

## Configuración obligatoria

Crear estos secrets en el entorno `production`, no en el nivel general del
repositorio:

```text
PROD_SSH_HOST
PROD_SSH_USER
PROD_SSH_PRIVATE_KEY
PROD_SSH_KNOWN_HOSTS
PROD_APP_DIR
PROD_DATABASE_URL
PROD_POSTGRES_USER
PROD_POSTGRES_PASSWORD
PROD_POSTGRES_DB
PROD_SECRET_KEY
PROD_ALLOWED_ORIGINS
PROD_AI_PROVIDER
PROD_AI_COMPLETION_PROVIDER
```

`PROD_SECRET_KEY` debe ser una cadena aleatoria de al menos 32 caracteres.
`PROD_ALLOWED_ORIGINS` debe ser JSON explícito, por ejemplo
`["https://glyphlog.qzz.io"]`; nunca `*`.

## Secrets según funcionalidades

El workflow exige las credenciales del proveedor seleccionado:

```text
PROD_OPENAI_API_KEY
PROD_OPENAI_BASE_URL
PROD_OPENAI_MODEL
PROD_ANTHROPIC_API_KEY
PROD_ANTHROPIC_MODEL
PROD_AWS_ACCESS_KEY_ID
PROD_AWS_SECRET_ACCESS_KEY
PROD_AWS_REGION
PROD_BEDROCK_REGION
PROD_BEDROCK_MODEL_ID
```

Las integraciones opcionales usan:

```text
PROD_GOOGLE_CLIENT_ID
PROD_VITE_GOOGLE_CLIENT_ID
PROD_IGDB_CLIENT_ID
PROD_IGDB_CLIENT_SECRET
PROD_YOUTUBE_API_KEY
```

No subir placeholders ni claves directamente en el chat. Para guardar un valor
desde el terminal sin mostrarlo:

```bash
printf '%s' "$NUEVO_VALOR" | bash scripts/gh.sh secret set NOMBRE --env production -R marmedsan6/GlyphLog
```

## Simkl

La conexión con Simkl es opcional y necesita estas variables:

```text
SIMKL_CLIENT_ID
SIMKL_CLIENT_SECRET
SIMKL_REDIRECT_URI
SIMKL_TOKEN_KEY
SIMKL_AUTHORIZE_URL
```

`SIMKL_TOKEN_KEY` es la clave con la que se cifran los tokens de cada persona y
se genera así:

```bash
openssl rand -hex 32
```

Son 32 bytes en hexadecimal, 64 caracteres. Cualquier otro contenido la deja
desactivada y la API lo avisa al arrancar. `SIMKL_CLIENT_SECRET` puede quedarse
vacío si la aplicación de Simkl es pública; `SIMKL_AUTHORIZE_URL` solo hace falta
para apuntar a otro host, por ejemplo en pruebas.

`SIMKL_REDIRECT_URI` debe coincidir carácter a carácter con la dirección
registrada en la aplicación de Simkl, incluidos el esquema, el dominio y la barra
final. Es la página de ajustes de la propia aplicación:

```text
https://<dominio>/profile/simkl
```

Cambiar o perder `SIMKL_TOKEN_KEY` deja ilegibles los tokens ya guardados: la
integración sigue en marcha, pero cada persona tiene que volver a conectar su
cuenta.

En un despliegue manual basta con escribirlas en `.env.production`. El workflow
`deploy-production.yml` reescribe ese fichero con las variables que mapea, y las
de Simkl aún no están: antes de usarlo hay que añadirlas o la conexión quedará
desactivada.

## Trakt

El catálogo de series y películas es opcional y necesita una sola variable:

```text
TRAKT_CLIENT_ID
```

Se copia del panel de la aplicación de Trakt. No hay secreto ni inicio de sesión:
la API manda ese identificador en cada petición y nada más. `TRAKT_BASE_URL` y
`TRAKT_IMAGE_BASE_URL` solo hacen falta para apuntar a otro host, por ejemplo en
pruebas.

Las aplicaciones de Trakt nacen en modo desarrollo. Antes de abrir el catálogo al
público hay que pedir el acceso de producción de solo lectura. Trakt borra las
claves que pasan 30 días sin usarse.

Sin `TRAKT_CLIENT_ID` no se buscan series ni películas, pero se pueden añadir a
mano y el resto de la aplicación funciona igual.

Trakt prohíbe enlazar sus imágenes. La API las descarga y las guarda en
`uploads/catalog`, dentro del volumen `uploads`; se sirven firmadas por
`/api/v1/external/images/…`, así que no dependen del dominio de Trakt. Al retirar
la fuente (`--purge-source trakt`) esas imágenes se borran a mano: ocupan sitio y
el comando no las toca.

En un despliegue manual, `TRAKT_CLIENT_ID` va en `.env.production`, que es el
`env_file` del contenedor `api`. El workflow `deploy-production.yml` todavía no la
mapea: si se despliega con él, hay que añadirla o el catálogo quedará apagado.

## Buzón de mensajes

```text
GLYPHLOG_ADMIN_USER_ID
```

Es el `id` de la cuenta que puede abrir `/inbox` y ver las capturas (ADR-044). Va en
`.env.production`. Vacía o sin poner, nadie ve el buzón, aunque los mensajes se siguen
guardando. Si no es un UUID, la API no arranca y lo dice.

## SSH confiable

`PROD_SSH_KNOWN_HOSTS` debe contener la salida verificada de `ssh-keyscan` para
el servidor. No se usa `StrictHostKeyChecking=no` ni se acepta TOFU durante el
despliegue.

Configurar también revisores obligatorios para el entorno `production` en
GitHub antes de permitir despliegues manuales.
