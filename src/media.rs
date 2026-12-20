//! Qué se puede convertir de un mensaje de Discord.

use reqwest::Url;
use serenity::model::channel::{Attachment, Embed};
use serenity::model::sticker::{StickerFormatType, StickerItem};

#[derive(Debug, PartialEq)]
pub enum Item {
    Url(String),
    /// Algo que reconocemos pero no podemos convertir: se avisa en Discord en vez de ignorarlo.
    Unsupported(&'static str),
}

const NO_VIDEO: &str = "los videos no se pueden convertir (solo imágenes y GIF)";

pub fn media_of(stickers: &[StickerItem], attachments: &[Attachment], embeds: &[Embed]) -> Vec<Item> {
    let mut out = Vec::new();
    for s in stickers {
        match s.format_type {
            StickerFormatType::Lottie => {} // JSON vectorial: no es una imagen
            StickerFormatType::Gif => out.push(Item::Url(format!("https://media.discordapp.net/stickers/{}.gif", s.id))),
            _ => out.push(Item::Url(format!("https://cdn.discordapp.com/stickers/{}.png", s.id))),
        }
    }
    for a in attachments {
        match a.content_type.as_deref().unwrap_or("") {
            ct if ct.starts_with("image/") => out.push(Item::Url(a.url.clone())),
            ct if ct.starts_with("video/") => out.push(Item::Unsupported(NO_VIDEO)),
            _ => {}
        }
    }
    for e in embeds {
        // Solo GIFs (Tenor/Giphy) y links a imágenes; no miniaturas de YouTube ni de páginas.
        let kind = e.kind.as_deref().unwrap_or("");
        if kind != "gifv" && kind != "image" {
            continue;
        }
        let pictures = [e.image.as_ref().map(|i| &i.url), e.thumbnail.as_ref().map(|t| &t.url)];
        let pictures: Vec<&String> = pictures.into_iter().flatten().collect();
        let urls: Vec<&String> = e.video.as_ref().map(|v| &v.url).into_iter().chain(pictures.iter().copied()).collect();
        if let Some(gif) = urls.iter().find_map(|u| gif_url(u)) {
            out.push(Item::Url(gif));
        } else if let Some(anim) = pictures.iter().find(|u| is_webp(u)) {
            // Klipy (el selector de GIFs de Discord) y otros: la miniatura del embed es un webp animado.
            out.push(Item::Url((*anim).clone()));
        } else if kind == "image" {
            if let Some(u) = urls.first() {
                out.push(Item::Url((*u).clone()));
            }
        } else {
            out.push(Item::Unsupported(NO_VIDEO));
        }
    }
    out
}

fn is_webp(raw: &str) -> bool {
    Url::parse(raw).is_ok_and(|u| u.path().ends_with(".webp"))
}

/// Discord entrega los GIF de Tenor y Giphy como mp4; pedimos la versión .gif del mismo archivo.
pub fn gif_url(raw: &str) -> Option<String> {
    let mut url = Url::parse(raw).ok()?;
    let host = url.host_str()?.to_owned();
    let path = url.path().to_owned();
    if host == "tenor.com" || host.ends_with(".tenor.com") {
        // /<id de 11><formato de 5>/<nombre>.<ext>: el formato lo da el código (AAAAC = gif), no la extensión.
        let mut parts = path.trim_start_matches('/').splitn(2, '/');
        let (id, name) = (parts.next()?, parts.next()?);
        if id.len() <= 5 || !id.is_char_boundary(id.len() - 5) {
            return None;
        }
        let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
        url.set_path(&format!("/{}AAAAC/{stem}.gif", &id[..id.len() - 5]));
        url.set_query(None);
        return Some(url.into());
    }
    if host == "imgur.com" || host.ends_with(".imgur.com") {
        // .gifv/.mp4 de Imgur: el mismo ID con .gif es el GIF original (puede pesar decenas de MB).
        let stem = path.strip_suffix(".mp4").or_else(|| path.strip_suffix(".gifv"))?;
        url.set_path(&format!("{stem}.gif"));
        url.set_query(None);
        return Some(url.into());
    }
    if host == "giphy.com" || host.ends_with(".giphy.com") {
        let stem = path.strip_suffix(".mp4").or_else(|| path.strip_suffix(".gif"))?;
        url.set_path(&format!("{stem}.gif"));
        url.set_query(None);
        return Some(url.into());
    }
    path.ends_with(".gif").then(|| raw.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sticker(id: &str, format: u8) -> StickerItem {
        serde_json::from_value(json!({"id": id, "name": "x", "format_type": format})).unwrap()
    }

    fn attachment(name: &str, content_type: &str) -> Attachment {
        serde_json::from_value(json!({
            "id": "1", "filename": name, "size": 1000, "height": 100, "width": 100,
            "url": format!("https://cdn.discordapp.com/attachments/1/2/{name}"),
            "proxy_url": format!("https://media.discordapp.net/attachments/1/2/{name}"),
            "content_type": content_type
        }))
        .unwrap()
    }

    fn embed(v: serde_json::Value) -> Embed {
        serde_json::from_value(v).unwrap()
    }

    // Formas reales que manda Discord para un link de Tenor y uno de Giphy.
    fn tenor() -> Embed {
        embed(json!({
            "type": "gifv", "url": "https://tenor.com/view/funny-cat-5dhfw7W12VU",
            "provider": {"name": "Tenor", "url": "https://tenor.co"},
            "thumbnail": {"url": "https://media.tenor.com/5dhfw7W12VUAAAAe/funny-cat.png", "proxy_url": "https://images-ext-1.discordapp.net/x", "width": 498, "height": 373},
            "video": {"url": "https://media.tenor.com/5dhfw7W12VUAAAPo/funny-cat.mp4", "proxy_url": "https://images-ext-1.discordapp.net/y", "width": 498, "height": 373}
        }))
    }

    #[test]
    fn stickers_por_formato() {
        let items = media_of(&[sticker("10", 1), sticker("11", 2), sticker("12", 3), sticker("13", 4)], &[], &[]);
        assert_eq!(items, vec![
            Item::Url("https://cdn.discordapp.com/stickers/10.png".into()),
            Item::Url("https://cdn.discordapp.com/stickers/11.png".into()),
            Item::Url("https://media.discordapp.net/stickers/13.gif".into()),
        ]);
    }

    #[test]
    fn adjuntos() {
        let items = media_of(&[], &[attachment("a.gif", "image/gif"), attachment("b.mp4", "video/mp4"), attachment("c.txt", "text/plain")], &[]);
        assert_eq!(items, vec![
            Item::Url("https://cdn.discordapp.com/attachments/1/2/a.gif".into()),
            Item::Unsupported(NO_VIDEO),
        ]);
    }

    #[test]
    fn tenor_pide_el_gif() {
        assert_eq!(media_of(&[], &[], &[tenor()]), vec![Item::Url("https://media.tenor.com/5dhfw7W12VUAAAAC/funny-cat.gif".into())]);
    }

    #[test]
    fn giphy_pide_el_gif() {
        let e = embed(json!({
            "type": "gifv", "url": "https://giphy.com/gifs/cat-JIX9t2j0ZTN9S",
            "video": {"url": "https://media.giphy.com/media/JIX9t2j0ZTN9S/giphy.mp4"},
            "thumbnail": {"url": "https://media.giphy.com/media/JIX9t2j0ZTN9S/giphy_s.gif"}
        }));
        assert_eq!(media_of(&[], &[], &[e]), vec![Item::Url("https://media.giphy.com/media/JIX9t2j0ZTN9S/giphy.gif".into())]);
    }

    #[test]
    fn imgur_pide_el_gif() {
        let e = embed(json!({
            "type": "gifv", "url": "https://i.imgur.com/A61SaA1.gifv",
            "provider": {"name": "Imgur", "url": "https://imgur.com"},
            "thumbnail": {"url": "https://i.imgur.com/A61SaA1.jpg?play"},
            "video": {"url": "https://i.imgur.com/A61SaA1.mp4"}
        }));
        assert_eq!(media_of(&[], &[], &[e]), vec![Item::Url("https://i.imgur.com/A61SaA1.gif".into())]);
        assert_eq!(gif_url("https://i.imgur.com/A61SaA1.gifv").as_deref(), Some("https://i.imgur.com/A61SaA1.gif"));
        assert_eq!(gif_url("https://i.imgur.com/A61SaA1.jpg"), None);
    }

    #[test]
    fn klipy_usa_la_miniatura_animada() {
        // Embed real que mandó Discord para un GIF del selector (Klipy): video mp4 + miniatura webp animada.
        let e = embed(json!({
            "type": "gifv", "url": "https://klipy.com/gifs/dragonite-spain",
            "provider": {"name": "Klipy", "url": "https://klipy.com"},
            "thumbnail": {"url": "https://static.klipy.com/ii/4493325008d34b7bf8cd6813cd5c1619/d6/f9/v1ySOV3K8oqWVLY.webp", "flags": 0},
            "video": {"url": "https://static.klipy.com/ii/4493325008d34b7bf8cd6813cd5c1619/d6/f9/BxlyOwVImhivCuSCmO.mp4"}
        }));
        assert_eq!(media_of(&[], &[], &[e]), vec![Item::Url(
            "https://static.klipy.com/ii/4493325008d34b7bf8cd6813cd5c1619/d6/f9/v1ySOV3K8oqWVLY.webp".into()
        )]);
    }

    #[test]
    fn link_a_imagen_y_otros_embeds() {
        let img = embed(json!({"type": "image", "url": "https://x.com/a.png", "thumbnail": {"url": "https://x.com/a.png"}}));
        let youtube = embed(json!({"type": "video", "url": "https://youtube.com/watch?v=1", "thumbnail": {"url": "https://i.ytimg.com/1.jpg"}, "video": {"url": "https://youtube.com/embed/1"}}));
        let gifv_raro = embed(json!({"type": "gifv", "url": "https://x.com/v", "video": {"url": "https://x.com/v.mp4"}}));
        assert_eq!(media_of(&[], &[], &[img, youtube, gifv_raro]), vec![
            Item::Url("https://x.com/a.png".into()),
            Item::Unsupported(NO_VIDEO),
        ]);
    }

    #[test]
    fn gif_url_casos_raros() {
        assert_eq!(gif_url("https://media.tenor.com/abc/x.mp4"), None); // ID demasiado corto
        assert_eq!(gif_url("https://example.com/v.mp4"), None);
        assert_eq!(gif_url("https://example.com/a.gif?x=1").as_deref(), Some("https://example.com/a.gif?x=1"));
        assert_eq!(gif_url("no es url"), None);
    }
}
