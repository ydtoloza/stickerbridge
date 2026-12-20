const { Client, GatewayIntentBits, Partials, StickerFormatType } = require('discord.js');
const { toWebp } = require('./convert');

const { DISCORD_TOKEN, OWNER_ID, EVOLUTION_URL, EVOLUTION_KEY, EVOLUTION_INSTANCE, WA_TO } = process.env;
const missing = Object.entries({ DISCORD_TOKEN, OWNER_ID, EVOLUTION_URL, EVOLUTION_KEY, EVOLUTION_INSTANCE, WA_TO })
  .filter(([, v]) => !v).map(([k]) => k);
if (missing.length) throw new Error(`Faltan variables en .env: ${missing.join(', ')} (ver .env.example)`);

// notConvertSticker: el webp ya viene hecho por ffmpeg/sharp; si Evolution lo reconvierte, puede perder la animación.
async function sendSticker(webp) {
  const res = await fetch(`${EVOLUTION_URL.replace(/\/+$/, '')}/message/sendSticker/${encodeURIComponent(EVOLUTION_INSTANCE)}`, {
    method: 'POST',
    headers: { apikey: EVOLUTION_KEY, 'Content-Type': 'application/json' },
    body: JSON.stringify({ number: WA_TO, sticker: webp.toString('base64'), notConvertSticker: true }),
  });
  if (!res.ok) throw new Error(`Evolution ${res.status}: ${(await res.text()).slice(0, 200)}`);
}

const dc = new Client({
  intents: [GatewayIntentBits.Guilds, GatewayIntentBits.GuildMessages,
    GatewayIntentBits.DirectMessages, GatewayIntentBits.MessageContent],
  partials: [Partials.Channel],
});

// Devuelve [{url, apng}] con todo lo convertible del mensaje.
function mediaOf(msg) {
  const out = [];
  for (const s of msg.stickers.values()) {
    if (s.format === StickerFormatType.Lottie) continue; // Lottie es JSON vectorial, ffmpeg no lo lee
    out.push({ url: s.url, apng: s.format === StickerFormatType.APNG });
  }
  for (const a of msg.attachments.values()) {
    if (/^(image|video)\//.test(a.contentType ?? '')) out.push({ url: a.url });
  }
  for (const e of msg.embeds) { // links de Tenor/Giphy
    const url = e.video?.url ?? e.image?.url ?? e.thumbnail?.url;
    if (url) out.push({ url });
  }
  return out;
}

dc.on('messageCreate', async (msg) => {
  if (msg.author.id !== OWNER_ID) return;
  let items = mediaOf(msg);
  if (!items.length && /https?:\/\//.test(msg.content)) {
    await new Promise((r) => setTimeout(r, 2500)); // Discord carga los embeds de links un poco después
    items = mediaOf(await msg.fetch());
  }

  for (const { url, apng } of items) {
    try {
      const res = await fetch(url);
      if (!res.ok) throw new Error(`descarga ${res.status}`);
      await sendSticker(await toWebp(Buffer.from(await res.arrayBuffer()), { apng }));
      await msg.react('✅');
    } catch (err) {
      console.error(err);
      // Discord rechaza respuestas >2000 caracteres (el error de ffmpeg trae todo su log); que eso no tumbe el bot.
      await msg.reply(`No pude enviarlo: ${err.message.split('\n')[0].slice(0, 300)}`).catch(console.error);
    }
  }
});

dc.once('clientReady', () => console.log(`Discord listo como ${dc.user.tag}`));
dc.login(DISCORD_TOKEN);
