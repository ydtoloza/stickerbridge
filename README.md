# discord-to-whatsapp-stickers

Bot de Discord que toma los stickers y GIFs que le mandas y te los reenvía a WhatsApp **como sticker** (animado si el original lo es), usando [Evolution API](https://github.com/evolution-foundation/evolution-api).

## Qué convierte

| Le mandas en Discord | Resultado en WhatsApp |
|---|---|
| Sticker de servidor (PNG, APNG, GIF) | Sticker (animado si corresponde) |
| GIF adjunto, imagen, video corto | Sticker |
| Link de Tenor o Giphy | Sticker animado |
| Sticker oficial de Discord (Lottie) | Se ignora: es una animación vectorial en JSON que ffmpeg no lee |

Todo se lleva a 512x512 en webp, que es el formato de los stickers de WhatsApp. Los animados se cortan a 6 s a 15 fps. Solo procesa mensajes del usuario de `OWNER_ID`, ya sea por mensaje directo al bot o en un canal donde esté el bot. Cuando envía un sticker, reacciona con ✅. Si algo falla, responde en Discord con el error.

## Requisitos

- Una instancia de [Evolution API](https://github.com/evolution-foundation/evolution-api) (v2) con tu WhatsApp conectado.
- Una aplicación de Discord con bot:
  1. Créala en <https://discord.com/developers/applications>.
  2. En **Bot**, copia el token y activa **Message Content Intent**.
  3. Invita el bot a un servidor donde estés (así puedes mandarle mensajes directos). Le alcanza con los permisos *View Channels*, *Send Messages*, *Read Message History* y *Add Reactions*:
     `https://discord.com/oauth2/authorize?client_id=<APPLICATION_ID>&scope=bot&permissions=68672`

## Correr con Docker

```sh
cp .env.example .env   # y completa las variables
docker compose up -d --build
docker compose logs -f
```

Si Evolution corre en la misma máquina con Docker, conecta el bot a su red y usa la URL interna. Para eso, crea un `docker-compose.override.yml` (está en `.gitignore`):

```yaml
services:
  discord-stickers:
    environment:
      EVOLUTION_URL: http://evolution_api:8080
    networks: [evolution]

networks:
  evolution:
    name: <red-de-evolution>   # docker network ls
    external: true
```

## Correr sin Docker

Necesitas Node.js 22 o superior y `ffmpeg` en el PATH.

```sh
npm install
cp .env.example .env
npm test    # prueba la conversión (GIF y webp animado → sticker 512x512)
npm start
```

## Variables

| Variable | Descripción |
|---|---|
| `DISCORD_TOKEN` | Token del bot de Discord |
| `OWNER_ID` | Tu ID de usuario de Discord. Solo se procesan tus mensajes |
| `EVOLUTION_URL` | URL base de Evolution API |
| `EVOLUTION_KEY` | API key de Evolution (header `apikey`) |
| `EVOLUTION_INSTANCE` | Nombre de la instancia de WhatsApp en Evolution |
| `WA_TO` | Número que recibe los stickers, con código de país y solo dígitos |

## Notas

- Usa un solo proceso por token: si conectas dos instancias del bot con el mismo `DISCORD_TOKEN`, las dos reciben los mismos mensajes.
- Si WhatsApp rechaza un sticker animado por tamaño (más de unos 500 KB), baja la calidad (`-q:v` / `quality`) en `convert.js`.
- Los stickers con sonido de WhatsApp todavía no se pueden enviar: Evolution API no tiene un endpoint para eso.

## Licencia

[MIT](LICENSE)
