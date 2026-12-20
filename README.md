# stickerbridge

Bot de Discord que toma los stickers y GIFs que le mandas y te los reenvía a WhatsApp **como sticker** (animado si el original lo es), usando [Evolution API](https://github.com/evolution-foundation/evolution-api).

Está escrito en Rust y genera un solo binario estático, sin ffmpeg ni librerías del sistema: la conversión usa [`image`](https://crates.io/crates/image) y libwebp, que se compila dentro del binario.

## Qué convierte

| Le mandas en Discord | Resultado en WhatsApp |
|---|---|
| Sticker de servidor (PNG, APNG, GIF) | Sticker (animado si corresponde) |
| GIF adjunto, imagen (PNG, JPEG, webp animado o no) | Sticker |
| GIF del selector de Discord (Klipy) o link de Tenor, Giphy o Imgur | Sticker animado: se usa el `.gif` o el webp animado en vez del mp4 que entrega Discord |
| Video adjunto (mp4, etc.) | No soportado: el bot avisa en Discord |
| Sticker oficial de Discord (Lottie) | Se ignora: es una animación vectorial en JSON, no una imagen |

Todo se lleva a 512x512 en webp, que es el formato de los stickers de WhatsApp. La imagen entra completa sin recortes: si no es cuadrada, quedan bordes transparentes, así que un GIF muy ancho se ve como una franja. Los animados se cortan a 6 s a 15 fps, con calidad 50, y una imagen de un solo cuadro sale como sticker fijo. Solo procesa mensajes del usuario de `OWNER_ID`, ya sea por mensaje directo al bot o en un canal donde esté el bot. Cuando envía un sticker, reacciona con ✅. Si algo falla, responde en Discord con el error.

## Requisitos

- Una instancia de [Evolution API](https://github.com/evolution-foundation/evolution-api) (v2, probado con 2.3.7) con tu WhatsApp conectado.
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

La primera compilación tarda unos 10 minutos en un servidor de 4 núcleos, porque compila Rust y libwebp. La imagen final pesa unos 33 MB.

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

Necesitas Rust (stable) y un compilador de C, que se usa para libwebp.

```sh
cp .env.example .env
cargo test            # conversión (GIF, APNG, webp, fijas, 6 s, 15 fps) y lectura de mensajes
cargo run --release   # lee .env de la carpeta actual
```

Para probar la conversión con tus propios archivos: `SB_SAMPLES=<carpeta> cargo test --release muestras_reales -- --ignored --nocapture`. Escribe `<archivo>.rust.webp` al lado de cada uno.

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

- Consumo medido: unos 2 MiB de RAM en reposo. Convierte un archivo a la vez en un núcleo: un GIF normal tarda alrededor de 1 s, y uno de Imgur de 47 MB, unos 4 s y 62 MiB de pico.
- Usa un solo proceso por token: si conectas dos instancias del bot con el mismo `DISCORD_TOKEN`, las dos reciben los mismos mensajes.
- Si WhatsApp rechaza un sticker animado por tamaño (más de unos 500 KB), baja `QUALITY` en `src/convert.rs`.
- Descarga como máximo 80 MB por archivo (los GIF de Imgur suelen pesar decenas de MB).
- Los GIF de X/Twitter y Reddit son videos mp4 sin versión .gif, así que no se convierten.
- Los stickers con sonido de WhatsApp todavía no se pueden enviar: Evolution API no tiene un endpoint para eso.

## Licencia

[MIT](LICENSE)
