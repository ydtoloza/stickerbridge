mod convert;
mod media;

use std::time::Duration;

use base64::Engine;
use reqwest::Url;
use serenity::all::{Context, EventHandler, GatewayIntents, Message, Ready, UserId};
use serenity::{async_trait, Client};

use convert::BoxError;
use media::Item;

const MAX_DOWNLOAD: u64 = 80 << 20;

struct Bot {
    owner: UserId,
    evolution: Url, // .../message/sendSticker/<instancia>
    key: String,
    to: String,
    http: reqwest::Client,
}

impl Bot {
    async fn send(&self, url: &str) -> Result<(), BoxError> {
        let mut res = self.http.get(url).send().await?;
        if !res.status().is_success() {
            return Err(format!("descarga {}", res.status().as_u16()).into());
        }
        // Tope de descarga: los GIF de Imgur pueden pesar ~50 MB; algo mucho más grande no vale la memoria.
        let too_big = || format!("el archivo pesa más de {} MB", MAX_DOWNLOAD >> 20);
        if res.content_length().is_some_and(|n| n > MAX_DOWNLOAD) {
            return Err(too_big().into());
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = res.chunk().await? {
            if bytes.len() + chunk.len() > MAX_DOWNLOAD as usize {
                return Err(too_big().into());
            }
            bytes.extend_from_slice(&chunk);
        }
        let webp = tokio::task::spawn_blocking(move || convert::to_webp(&bytes)).await??;
        // notConvertSticker: el webp ya está listo; si Evolution lo reconvierte, puede perder la animación.
        let body = serde_json::json!({
            "number": self.to,
            "sticker": base64::engine::general_purpose::STANDARD.encode(webp),
            "notConvertSticker": true,
        });
        let res = self.http.post(self.evolution.clone()).header("apikey", &self.key).json(&body).send().await?;
        if !res.status().is_success() {
            let status = res.status().as_u16();
            let text: String = res.text().await.unwrap_or_default().chars().take(200).collect();
            return Err(format!("Evolution {status}: {text}").into());
        }
        Ok(())
    }
}

#[async_trait]
impl EventHandler for Bot {
    async fn message(&self, ctx: Context, msg: Message) {
        if msg.author.id != self.owner {
            return;
        }
        let mut items = media::media_of(&msg.sticker_items, &msg.attachments, &msg.embeds);
        if items.is_empty() && msg.content.contains("http") {
            tokio::time::sleep(Duration::from_millis(2500)).await; // Discord carga los embeds de links un poco después
            if let Ok(m) = msg.channel_id.message(&ctx.http, msg.id).await {
                items = media::media_of(&m.sticker_items, &m.attachments, &m.embeds);
            }
        }
        for item in items {
            let result = match item {
                Item::Url(url) => self.send(&url).await,
                Item::Unsupported(why) => Err(why.into()),
            };
            match result {
                Ok(()) => {
                    if let Err(e) = msg.react(&ctx.http, '✅').await {
                        eprintln!("reacción: {e}");
                    }
                }
                Err(e) => {
                    eprintln!("error: {e}");
                    // Discord rechaza respuestas de más de 2000 caracteres.
                    let line: String = e.to_string().lines().next().unwrap_or("").chars().take(300).collect();
                    if let Err(e) = msg.reply(&ctx.http, format!("No pude enviarlo: {line}")).await {
                        eprintln!("respuesta: {e}");
                    }
                }
            }
        }
    }

    async fn ready(&self, _: Context, ready: Ready) {
        println!("Discord listo como {}", ready.user.tag());
    }
}

fn env(key: &str) -> Option<String> {
    std::env::var(key).ok().map(|v| v.trim().to_owned()).filter(|v| !v.is_empty())
}

#[tokio::main]
async fn main() {
    let _ = dotenvy::dotenv(); // .env opcional fuera de Docker
    let keys = ["DISCORD_TOKEN", "OWNER_ID", "EVOLUTION_URL", "EVOLUTION_KEY", "EVOLUTION_INSTANCE", "WA_TO"];
    let missing: Vec<&str> = keys.into_iter().filter(|k| env(k).is_none()).collect();
    if !missing.is_empty() {
        eprintln!("Faltan variables en .env: {} (ver .env.example)", missing.join(", "));
        std::process::exit(1);
    }
    let get = |k: &str| env(k).unwrap();

    let owner: u64 = get("OWNER_ID").parse().unwrap_or_else(|_| {
        eprintln!("OWNER_ID debe ser un número (tu ID de usuario de Discord)");
        std::process::exit(1);
    });
    let mut evolution = Url::parse(&get("EVOLUTION_URL")).unwrap_or_else(|e| {
        eprintln!("EVOLUTION_URL no es una URL válida: {e}");
        std::process::exit(1);
    });
    evolution
        .path_segments_mut()
        .expect("EVOLUTION_URL debe ser http(s)")
        .pop_if_empty()
        .extend(["message", "sendSticker", &get("EVOLUTION_INSTANCE")]);

    let bot = Bot {
        owner: UserId::new(owner),
        evolution,
        key: get("EVOLUTION_KEY"),
        to: get("WA_TO"),
        http: reqwest::Client::builder().timeout(Duration::from_secs(60)).build().expect("cliente HTTP"),
    };
    let intents = GatewayIntents::GUILDS
        | GatewayIntents::GUILD_MESSAGES
        | GatewayIntents::DIRECT_MESSAGES
        | GatewayIntents::MESSAGE_CONTENT;
    let mut client = Client::builder(get("DISCORD_TOKEN"), intents).event_handler(bot).await.expect("cliente de Discord");
    if let Err(e) = client.start().await {
        eprintln!("Discord: {e}");
        std::process::exit(1);
    }
}
