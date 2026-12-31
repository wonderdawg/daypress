use super::image;
use std::io::Read;

pub fn fetch(url: &str, limit: u64) -> Option<Vec<u8>> {
    fetch_as(url, limit, "*/*")
}

fn fetch_as(url: &str, limit: u64, accept: &str) -> Option<Vec<u8>> {
    let headers = [
        ("User-Agent", "Daypress/1.0 (VioletOS reader)"),
        ("Accept", accept),
    ];
    let (code, _, stream) = violet::http::get_stream_follow(url, &headers, &headers, 5).ok()?;
    if code != 200 {
        return None;
    }
    let mut bytes = Vec::new();
    stream.take(limit + 1).read_to_end(&mut bytes).ok()?;
    if bytes.starts_with(&[31, 139]) {
        return violet::http::gunzip_with_limit(&bytes, limit as usize).ok();
    }
    (bytes.len() <= limit as usize).then_some(bytes)
}

pub fn unescape(s: &str) -> String {
    let mut out = String::new();
    for (i, part) in s.split('&').enumerate() {
        if i == 0 {
            out.push_str(part);
            continue;
        }
        if let Some((name, rest)) = part.split_once(';') {
            let ch = match name {
                "amp" => Some('&'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some(' '),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "rsquo" => Some('’'),
                "lsquo" => Some('‘'),
                "ndash" => Some('–'),
                "mdash" => Some('—'),
                "ldquo" => Some('“'),
                "rdquo" => Some('”'),
                _ => name
                    .strip_prefix("#x")
                    .and_then(|n| u32::from_str_radix(n, 16).ok())
                    .or_else(|| name.strip_prefix('#')?.parse().ok())
                    .and_then(char::from_u32),
            };
            if let Some(c) = ch {
                out.push(c);
                out.push_str(rest);
                continue;
            }
        }
        out.push('&');
        out.push_str(part);
    }
    out
}

pub fn read(url: &str) -> Option<(Vec<String>, String)> {
    if !super::feed::allowed(url) {
        return None;
    }
    let bytes = fetch(url, 8_000_000)?;
    let html = String::from_utf8_lossy(&bytes);
    let photo = html.split("<meta").skip(1)
        .filter_map(|s| s.split_once('>'))
        .filter(|(tag, _)| matches!(attr(tag, "property").or_else(|| attr(tag,"name")),
            Some("og:image" | "og:image:secure_url" | "twitter:image" | "twitter:image:src")))
        .filter_map(|(tag, _)| attr(tag, "content").map(unescape))
        .find(|src| image_allowed(src))
        .unwrap_or_default();
    let body = free_body(&html, url)?;

    let mut paragraphs = Vec::new();
    for block in body.split("<p").skip(1) {
        if !block.starts_with([' ', '>']) {
            continue;
        }
        let Some((_, content)) = block.split_once('>') else {
            continue;
        };
        let Some((inner, _)) = content.split_once("</p>") else {
            continue;
        };
        let mut text = String::new();
        for (n, segment) in inner.split('<').enumerate() {
            if n == 0 {
                text.push_str(segment);
            } else if let Some((tag, tail)) = segment.split_once('>') {
                if !tag.contains("visually-hidden") && !tag.starts_with("!--") {
                    text.push_str(tail);
                }
            }
        }
        let line = unescape(&text)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if !line.is_empty() {
            paragraphs.push(line);
        }
    }
    if paragraphs
        .iter()
        .map(|s| s.split_whitespace().count())
        .sum::<usize>()
        < 80
    {
        return None;
    }
    readable(&paragraphs).then_some((paragraphs, photo))
}

pub fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    tag.match_indices(name).find_map(|(i, _)| {
        if i > 0 && !tag[..i].ends_with(char::is_whitespace) { return None; }
        let value = tag[i+name.len()..].trim_start().strip_prefix('=')?.trim_start();
        let quote = value.chars().next()?;
        if !matches!(quote, '\'' | '"') { return None; }
        Some(value[1..].split_once(quote)?.0)
    })
}

pub fn image_allowed(src: &str) -> bool {
    if src.len() > 4096 { return false; }
    super::feed::allowed(src) || matches!(
        src.strip_prefix("https://").and_then(|s| s.split_once('/')).map(|v| v.0),
        Some("ichef.bbci.co.uk" | "i.guim.co.uk" | "media.guim.co.uk" |
             "substackcdn.com" | "substack-post-media.s3.amazonaws.com" |
             "media.npr.org" | "cdn.arstechnica.net" | "techcrunch.com" |
             "static01.nyt.com" | "media.wired.com" | "static.dw.com" |
             "www.aljazeera.com" | "i0.wp.com" | "images.theconversation.com" |
             "i.cbc.ca" | "cdn.vox-cdn.com" | "platform.theverge.com"))
}

pub fn photo(src: &str) -> Option<image::DecodedImage> {
    if !image_allowed(src) { return None; }
    let bytes = fetch_as(src, 4_000_000, "image/jpeg,image/png,image/gif")?;
    image::decode(&bytes, 656)
}

// A successful HTTP request can still be a login page, a teaser or a live index.
fn free_body<'a>(html: &'a str, url: &str) -> Option<&'a str> {
    let (article, _) = html.split_once("<article")?.1.split_once("</article>")?;
    let flags = html
        .split("\"isAccessibleForFree\"")
        .skip(1)
        .filter_map(|v| v.trim_start().strip_prefix(':'))
        .map(|v| v.trim_start().trim_start_matches('"'));
    let mut free = false;
    let flat = html
        .to_ascii_lowercase()
        .replace([' ', '\t', '\r', '\n'], "");
    if [
        "\"isaccessibleforfree\":false",
        "\"isaccessibleforfree\":\"false\"",
        "\"is_paid\":true",
        "\"audience\":\"only_paid\"",
    ]
    .iter()
    .any(|k| flat.contains(k))
    {
        return None;
    }
    free |= flat.contains("\"isaccessibleforfree\":true")
        || flat.contains("\"isaccessibleforfree\":\"true\"")
        || flat.contains("\"audience\":\"everyone\"");
    for flag in flags {
        if flag.starts_with("false") {
            return None;
        }
        free |= flag.starts_with("true");
    }
    if url.contains("/live/") || url.contains("/video/") {
        return None;
    }
    if url.starts_with("https://www.theguardian.com/") {
        if !free {
            return None;
        }
        return Some(article.split_once("data-gu-name=\"body\"")?.1);
    }
    if (url.starts_with("https://www.bbc.com/news/articles/")
        || url.starts_with("https://www.bbc.co.uk/news/articles/"))
        && article.contains("ArticleWrapper")
    {
        return Some(article.split_once("data-testid=\"rich-text\"")?.1);
    }
    let lower = article.to_ascii_lowercase();
    if !free
        || [
            "paywall",
            "subscriber-only",
            "premium-content",
            "post-ufi-subscribe",
            "paywall-jump",
        ]
        .iter()
        .any(|k| lower.contains(k))
    {
        return None;
    }
    Some(article)
}
fn readable(lines: &[String]) -> bool {
    let text = lines.join(" ").to_lowercase().replace('\u{a0}', " ");
    !text.trim().is_empty()
        && !text.ends_with('…')
        && !text.ends_with("...")
        && ![
            "subscription required",
            "paid subscribers",
            "already a subscriber",
            "become a paid subscriber",
            "upgrade to paid",
            "continue reading by",
            "subscribe to unlock",
            "log in to continue",
            "premium subscribers",
            "this post is for",
            "subscribe to read",
            "subscribe to continue",
            "sign in to continue",
            "sign in to read",
            "register to read",
            "register to continue",
            "subscribers only",
            "subscriber-only content",
            "unlock this article",
            "this article is for subscribers",
            "start your free trial",
            "get 14 day free trial",
            "read the full article",
            "this is a preview",
        ]
        .iter()
        .any(|s| text.contains(s))
}
