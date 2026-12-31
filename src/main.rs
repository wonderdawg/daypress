mod feed;
mod slide;
use slide::Slide;
mod personal;
mod sources;
const PREFS: &str = "/data/daypress.sources";
#[allow(dead_code)]
mod image;
mod publisher;
mod thumbs;
mod typeface;
use fp::scroll::{Scroller, stamp};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::mpsc::{self, Sender};
use std::time::{Duration, Instant};
use thumbs::key;
use typeface::Type;
use violet::faceplate::{self as fp, Typography, studio as st};
use violet::{Canvas, Screen, device};
const FOOT: f32 = 800.;
const TOP: f32 = 122.;
const SAVED: &str = "/data/daypress";
const INK: u32 = 0xff241b14;
const RED: u32 = 0xff903617;
const PAPER: u32 = 0xffffd5ad;
const RULE: u32 = 0xffc79e7c;
fn field<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}
fn meta(item: &Value) -> String {
    let delta = (violet::time::now_utc() - item["published"].as_i64().unwrap_or(0)).max(0);
    let age = match delta {
        0..60 => "now".into(),
        60..3600 => format!("{} min ago", delta / 60),
        3600..86400 => format!("{} hr ago", delta / 3600),
        _ => format!("{}d ago", delta / 86400),
    };
    format!("{} · {age}", field(item, "source"))
}
struct Card {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    photo: f32,
    title: Vec<String>,
    size: u8,
}
struct Reader {
    settings: bool,
    off: feed::Disabled,
    personal: bool,
    pulling: bool,
    bold: Type,
    body: Type,
    items: Vec<Value>,
    selected: Option<Value>,
    lines: Vec<String>,
    title: Vec<String>,
    scroll: f32,
    list_scroll: f32,
    previews: image::ImageCache,
    fades: HashMap<String, Instant>,
    cards: Vec<Card>,
    photos: image::ImageCache,
    message: String,
    loading: bool,
    city: usize,
    status: String,
}
impl Reader {
    fn layout(&mut self) {
        self.cards.clear();
        for (i, item) in self.items.iter().enumerate() {
            let wide = i % 3 == 0;
            let (x, w, photo, size) = if wide {
                (16., 328., 185., 26)
            } else {
                (if i % 3 == 1 { 16. } else { 187. }, 157., 104., 18)
            };
            let title = self.bold.wrap(field(item, "title"), size, w);

            self.cards.push(Card {
                x,
                y: 0.,
                w,
                h: 0.,
                photo,
                title,
                size,
            });
        }
        self.reflow();
    }
    // Reuse wrapped titles. Only reserve space for pixels we can draw.
    fn reflow(&mut self) {
        let mut y = 0.;
        let mut next: f32 = 0.;
        for i in 0..self.cards.len() {
            if i == 3 && self.personal { next += 34.; }
            if i % 3 != 2 { y = next; }
            let has_image = self.picture(field(&self.items[i], "url")).is_some();
            let card = &mut self.cards[i];
            card.y = y;
            card.h = 64. + card.title.len() as f32 * (card.size as f32 + 2.)
                + if has_image { card.photo } else { 0. };
            next = next.max(y + card.h);
        }
    }
    fn picture(&self, url: &str) -> Option<&image::DecodedImage> {
        self.photos
            .peek(key(url))
            .or_else(|| self.previews.peek(key(url)))
    }
    fn opacity(&self, url: &str) -> u32 {
        self.fades.get(key(url)).map_or(255, |t| {
            (t.elapsed().as_millis() * 255 / 180).min(255) as u32
        })
    }
    fn lead(&self) -> f32 {
        if self
            .selected
            .as_ref()
            .and_then(|i| self.picture(field(i, "url")))
            .is_some()
        {
            201.
        } else {
            0.
        }
    }
    fn top(&self) -> f32 {
        if self.selected.is_some() { 86. } else { TOP }
    }
    fn bottom(&self) -> f32 {
        FOOT
    }
    fn limit(&self) -> f32 {
        if self.settings {
            return (sources::ALL.len() as f32 * 54. + 30. - (FOOT - TOP)).max(0.);
        }
        let h = if self.selected.is_some() {
            self.lead() + self.title.len() as f32 * 30. + self.lines.len() as f32 * 26. + 54.
        } else {
            self.cards.iter().map(|c| c.y + c.h).fold(0., f32::max)
        };
        (h + 30. - (self.bottom() - self.top())).max(0.)
    }
    fn draw(&self, c: &mut Canvas, f: &Typography) {
        c.fill(st::rect(0., 0., 360., 800.), PAPER);
        if self.settings {
            self.bold.ink(
                c,
                "Publications",
                (360. - self.bold.width("Publications", 30)) / 2.,
                37.,
                30,
                INK,
            );
            fp::icon(c, "chevron-left", 16., 48., 23., INK);
            c.fill(st::rect(16., 84., 328., 2.), INK);
            f.label(
                c,
                fp::t().fine,
                &format!(
                    "{} OF {} ON",
                    sources::ALL.len() - self.off.len(),
                    sources::ALL.len()
                ),
                16.,
                93.,
                RED,
            );
            f.label_end(c, fp::t().fine, "ALL", 250., 93., INK);
            f.label_end(c, fp::t().fine, "NONE", 344., 93., INK);
            let clip = c.clip();
            c.set_clip(st::rect(0., TOP, 360., FOOT - TOP));
            for (i, (name, _, cat, _)) in sources::ALL.iter().enumerate() {
                let y = TOP + i as f32 * 54. - self.scroll;
                if y + 54. < TOP {
                    continue;
                }
                if y > FOOT {
                    break;
                }
                c.fill(st::rect(16., y, 328., 0.7), RULE);
                let on = !self.off.contains(*name);
                let mut sz = 18;
                while sz > 11 && self.bold.width(name, sz) > 283. {
                    sz -= 1
                }
                self.bold.ink(
                    c,
                    name,
                    16.,
                    y + 6.,
                    sz,
                    if on { INK } else { st::TILE_INK },
                );
                f.label(c, fp::t().fine, cat, 16., y + 30., st::TILE_INK);
                c.fill(
                    st::rect(321., y + 16., 19., 19.),
                    if on { RED } else { INK },
                );
                if on {
                    fp::icon(c, "check", 322., y + 17., 17., PAPER)
                } else {
                    c.fill(st::rect(322., y + 17., 17., 17.), PAPER)
                }
            }
            c.set_clip(clip);
            return;
        }
        let reader = self.selected.is_some();
        let name = if let Some(item) = &self.selected {
            field(item, "source")
        } else {
            "Daypress"
        };
        let mut size = if reader { 24 } else { 37 };
        while size > 11 && self.bold.width(name, size) > 250. {
            size -= 1
        }
        self.bold.ink(
            c,
            name,
            (360. - self.bold.width(name, size)) / 2.,
            if reader { 44. } else { 34. },
            size,
            INK,
        );
        if reader {
            fp::icon(c, "chevron-left", 16., 48., 23., INK);
            fp::icon(c, "copy", 320., 48., 22., INK);
        } else {
            for (y, x) in [(51., 325.), (58., 335.), (65., 328.)] {
                c.fill(st::rect(319., y - 0.75, 23., 1.5), INK);
                c.circle(x * 2., y * 2., 6., INK);
                c.circle(x * 2., y * 2., 3., PAPER);
            }
            c.fill(st::rect(16., 84., 328., 2.), INK);
            c.fill(st::rect(16., 111., 328., 0.8), INK);
            let date = violet::time::local(violet::time::zone(self.city), violet::time::now_utc())
                .map(|l| l.date().to_uppercase())
                .unwrap_or_default();
            f.label(c, fp::t().fine, &date, 16., 91., INK);
            let tag = if self.pulling {
                "RELEASE TO REFRESH"
            } else if self.loading {
                "UPDATING…"
            } else if self.status == "OFFLINE" {
                "OFFLINE"
            } else if self.personal {
                "FOR ME"
            } else {
                &self.status
            };
            f.label_end(c, fp::t().fine, tag, 344., 91., INK);
        }
        let clip = c.clip();
        c.set_clip(st::rect(0., self.top(), 360., self.bottom() - self.top()));
        if let Some(item) = &self.selected {
            let mut y = self.top() - self.scroll;
            f.label(c, fp::t().fine, &meta(item), 18., y, st::TILE_INK);
            y += 23.;
            for line in &self.title {
                self.bold.ink(c, line, 18., y, 27, INK);
                y += 30.
            }
            y += 12.;
            if let Some(img) = self.picture(field(item, "url")) {
                cover(c, img, 18., y, 324., 184., self.opacity(field(item, "url")));
                y += 201.;
            }
            for line in &self.lines {
                if y > FOOT {
                    break;
                }
                if y >= self.top() - 27. {
                    self.body.ink(c, line, 18., y, 18, INK);
                }
                y += 26.
            }
            if !self.message.is_empty() {
                f.label_mid(
                    c,
                    fp::t().fine,
                    &self.message,
                    0.,
                    360.,
                    self.bottom() - 32.,
                    RED,
                );
            }
        } else {
            if self.items.is_empty() {
                f.label_mid(
                    c,
                    fp::t().body,
                    if self.off.len() == sources::ALL.len() {
                        "Choose publications in Settings."
                    } else if self.loading {
                        "Finding readable stories…"
                    } else {
                        "Pull down to try again."
                    },
                    0.,
                    360.,
                    220.,
                    INK,
                );
            }
            for (i, r) in self.cards.iter().enumerate() {
                let mut y = TOP + r.y - self.scroll;
                if i == 3 && self.personal && y < FOOT + 36. {
                    f.label(c, fp::t().fine, "WORLD EDITION", 16., y - 23., RED);
                }
                if y > FOOT {
                    break;
                }
                if y + r.h < TOP {
                    continue;
                }
                let item = &self.items[i];
                let url = field(item, "url");
                if r.y > 0. {
                    c.fill(st::rect(r.x, y, r.w, 0.6), RULE);
                    y += 10.;
                }
                if let Some(img) = self.picture(url) {
                    cover(c, img, r.x, y, r.w, r.photo, self.opacity(url));
                    y += r.photo + 8.;
                }
                let section = field(item, "section");
                let section = if section.is_empty() {
                    "WORLD".into()
                } else {
                    section.to_uppercase()
                };
                f.label(
                    c,
                    fp::t().fine,
                    &f.fit(fp::t().fine, &section, r.w - 20.),
                    r.x,
                    y,
                    RED,
                );
                y += 17.;
                for line in &r.title {
                    self.bold.ink(c, line, r.x, y, r.size, INK);
                    y += r.size as f32 + 2.;
                }
                f.label(
                    c,
                    fp::t().fine,
                    &f.fit(fp::t().fine, &meta(item), r.w),
                    r.x,
                    y + 5.,
                    st::TILE_INK,
                );
            }
        }
        c.set_clip(clip);
        // Ease the last pixels into the paper, without obscuring either end at rest.
        let head = if reader {
            (self.scroll / 18.).clamp(0., 1.)
        } else {
            0.
        };
        let foot = ((self.limit() - self.scroll) / 26.).clamp(0., 1.);
        for i in 0..64 {
            let t = 1. - i as f32 / 63.;
            let weight = 255. * t * t * (3. - 2. * t);
            c.blend_span8(1600 - 1 - i, 0, 720, PAPER, (weight * foot) as u8);
            if i % 2 == 0 && head > 0. {
                c.blend_span8(
                    (self.top() * 2.) as i32 + i / 2,
                    0,
                    720,
                    PAPER,
                    (weight * head) as u8,
                );
            }
        }
    }
    fn article(&mut self, item: Value) {
        if !feed::valid(&item) {
            return;
        }
        self.title = self.bold.wrap(field(&item, "title"), 27, 324.);
        self.lines.clear();
        self.scroll = 0.;
        self.message.clear();
        for p in item["paragraphs"].as_array().unwrap() {
            self.lines
                .extend(self.body.wrap(p.as_str().unwrap(), 18, 324.));
            self.lines.push(String::new());
        }
        self.selected = Some(item);
    }
}
fn cover(c: &mut Canvas, img: &image::DecodedImage, x: f32, y: f32, w: f32, h: f32, alpha: u32) {
    let old = c.clip();
    c.set_clip(old.intersect(st::rect(x, y, w, h)));
    let scale = (w / img.width as f32).max(h / img.height as f32);
    let (dw, dh) = (img.width as f32 * scale, img.height as f32 * scale);
    image::blit(
        c,
        img,
        st::rect(x + (w - dw) / 2., y + (h - dh) / 2., dw, dh),
        alpha,
    );
    c.set_clip(old);
}
enum Update {
    Ready,
    Thumb(String, image::DecodedImage, bool),
    Picture(String, Option<image::DecodedImage>, bool),
}
fn load(
    tx: &Sender<Update>,
    url: String,
    src: String,
    alternate: String,
    cached: bool,
    save: &Sender<(String, image::DecodedImage)>,
) {
    let save = save.clone();
    let tx = tx.clone();
    std::thread::spawn(move || {
        let primary = publisher::photo(&src);
        let retry_primary = primary.is_none() && publisher::image_allowed(&src);
        let picture = primary.or_else(|| {
            if cached { None } else { publisher::photo(&alternate) }
        });
        // A restored thumbnail is already on disk. Upgrading the displayed
        // photo shouldn't rewrite it or evict other offline previews.
        let preview = if cached { None } else { picture.clone() };
        let _ = tx.send(Update::Picture(url.clone(), picture, retry_primary));
        if let Some(img) = preview {
            let _ = save.send((key(&url).to_owned(), img));
        }
    });
}
fn main() {
    let mut screen = Screen::open().unwrap();
    let mut canvas = screen.canvas();
    let f = Typography::load();
    let events = violet::events().unwrap();
    let mut rx = mpsc::channel::<feed::ResultSet>().1;
    let mut remaining = 0usize;
    let mut online = false;
    let mut next_poll = Instant::now();
    let mut manual = false;
    let mut ranked_at = None::<Instant>;
    let mut new_stories = false;
    let mut last_batch = None::<Instant>;
    let mut pending = false;

    let mut cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let mut history = personal::reads();
    let mut ai = false;
    let mut last_ai = None::<Instant>;
    let mut focus = true;
    let mut elapsed = 0f32;
    let mut depth = 0f32;
    let mut tick = Instant::now();
    let mut touch = tick;
    let off: feed::Disabled = std::fs::read(PREFS)
        .ok()
        .and_then(|s| serde_json::from_slice(&s).ok())
        .unwrap_or_default();
    let mut prior_off = off.clone();
    let (updates, results) = mpsc::channel();
    let mut inflight = HashSet::new();
    let mut retry = HashMap::<String, Instant>::new();
    let mut reflow = false;
    let mut active = 0;
    let saved = std::fs::read_to_string(SAVED)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .unwrap_or_default();
    let mut cached: Vec<Value> = saved["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|i| feed::valid(i) && !off.contains(field(i, "source")))
        .cloned()
        .collect();
    let mut checks: feed::Checks =
        serde_json::from_value(saved["checked"].clone()).unwrap_or_default();
    drop(saved);
    let mut edition = cached.clone();
    let personalized = personal::rank(&mut cached, &history);
    let mut app = Reader {
        personal: personalized,
        settings: false,
        off,
        pulling: false,
        city: violet::sys("get time.city").trim().parse().unwrap_or(0),
        status: "WORLD EDITION".into(),
        bold: Type::new(include_bytes!("fonts/PT_Serif-Web-Bold.ttf")),
        body: Type::new(include_bytes!("fonts/PT_Serif-Web-Regular.ttf")),
        title: vec![],
        cards: vec![],
        fades: HashMap::new(),
        previews: image::ImageCache::new(12 << 20),
        photos: image::ImageCache::new(12 << 20),
        items: cached,
        selected: None,
        lines: vec![],
        scroll: 0.,
        list_scroll: 0.,
        message: "Saved edition".into(),
        loading: true,
    };
    let save = thumbs::start(updates.clone());
    let mut restored = false;
    app.layout();
    let mut motion = Scroller::new(app.bottom() - app.top(), app.limit());
    let mut forward = true;
    let mut waiting = true;
    let mut allowed = false;
    let mut pressed_item = None;
    let mut drag: Option<(f32, f32, bool)> = None;
    let mut slide: Option<Slide> = None;
    let mut edge_candidate = false;
    let mut at_top = false;
    let mut dirty = true;
    loop {
        let dt = tick.elapsed().as_secs_f32();
        tick = Instant::now();
        if let Some(page) = slide.as_mut() {
            if page.moving() { dirty = true; }
            if let Some(back) = page.step() {
                slide = None;
                if back {
                    if let Some(item) = app.selected.take() {
                        personal::record(&mut history, &item, elapsed, depth);
                    }
                    app.scroll = app.list_scroll.min(app.limit());
                    app.message.clear();
                    motion.resize(app.bottom() - app.top(), app.limit());
                    motion.set(app.scroll);
                }
            }
        }
        if focus && slide.is_none() && app.selected.is_some() && touch.elapsed().as_secs() < 45 {
            elapsed += dt.min(0.25);
            depth = depth.max((app.scroll / app.limit().max(1.)).clamp(0., 1.));
        }
        if focus
            && !ai
            && last_ai.is_none_or(|t| t.elapsed().as_secs() > 180)
            && !history.is_empty()
            && !app.settings
            && app.selected.is_none()
            && !waiting
            && edition.len() >= 4
        {
            match violet::sys("consent llm").trim() {
                "allow" => {
                    personal::enrich(&edition);
                    last_ai = Some(Instant::now());
                    ai = true
                }
                "pending" => {}
                _ => ai = true,
            }
        }
        if focus && retry.values().any(|t| *t <= Instant::now()) {
            retry.retain(|_, t| *t > Instant::now());
            dirty = true;
        }
        if !waiting
            && remaining == 0
            && allowed
            && focus
            && !app.settings
            && Instant::now() >= next_poll
        {
            waiting = true
        }
        if waiting && remaining == 0 && focus && !app.settings {
            match violet::sys("consent net").trim() {
                "pending" => {}
                "allow" => {
                    waiting = false;
                    allowed = true;
                    let ids = feed::due(&app.off, &checks, violet::time::now_utc(), std::mem::take(&mut manual));
                    remaining = ids.len();
                    online = false;
                    if remaining == 0 {
                        app.loading = false;
                        next_poll = Instant::now() + Duration::from_secs(60)
                    } else {
                        let (tx, receiver) = mpsc::channel();
                        rx = receiver;
                        cancel = feed::start(&edition, ids, tx);
                        app.loading = true;
                        eprintln!("daypress: checking {} publications", remaining);
                    }
                    dirty = true;
                }
                _ => {
                    waiting = false;
                    allowed = false;
                    app.loading = false;
                    app.status = "OFFLINE".into();
                    dirty = true
                }
            }
        }
        while let Ok(update) = results.try_recv() {
            let prior = app.lead();
            reflow = true;
            match update {
                Update::Ready => restored = true,
                Update::Thumb(url, img, local) => {
                    if local && app.photos.peek(&url).is_some() {
                        continue;
                    }
                    app.previews.insert(url, Rc::new(img));
                }
                Update::Picture(url, picture, retry_primary) => {
                    active -= 1;
                    let k = key(&url).to_owned();
                    inflight.remove(&k);
                    if picture.is_none() || retry_primary {
                        retry.insert(k.clone(), Instant::now() + Duration::from_secs(90));
                    }
                    if let Some(img) = picture {
                        if let Some(old) = app.picture(&k) {
                            eprintln!("daypress: photo {}x{} -> {}x{}", old.width, old.height, img.width, img.height);
                        } else {
                            app.fades.insert(k.clone(), Instant::now());
                        }
                        if retry_primary {
                            app.previews.insert(k, Rc::new(img));
                        } else {
                            app.photos.insert(k, Rc::new(img));
                        }
                    }
                }
            }
            if (app.scroll > 0. || motion.tracking()) && app.lead() != prior {
                motion.shifts(app.lead() - prior);
            }
            dirty = true;
        }
        if reflow {
            let in_feed = app.selected.is_none() && !app.settings;
            let offset = if in_feed { app.scroll } else { app.list_scroll };
            let anchor = app.cards.iter().enumerate().rev().find(|(_, c)| c.y <= offset)
                .map(|(i,c)| (i,c.y));
            app.reflow();
            if let Some((i, old)) = anchor {
                let shift = app.cards[i].y - old;
                if in_feed { motion.shifts(shift); } else { app.list_scroll += shift; }
            }
            reflow = false;
        }
        while remaining > 0 {
            let batch = match rx.try_recv() {
                Ok(b) => b,
                Err(mpsc::TryRecvError::Empty) => break,
                Err(_) => {
                    remaining = 0;
                    app.loading = false;
                    next_poll = Instant::now() + Duration::from_secs(60);
                    dirty = true;
                    break;
                }
            };
            remaining -= 1;
            let now = violet::time::now_utc();
            checks.insert(
                sources::ALL[batch.id].0.into(),
                if batch.online { now } else { -now },
            );
            online |= batch.online;
            new_stories |= !batch.rows.is_empty();
            if batch.online
                && (!batch.rows.is_empty()
                    || edition.iter().any(|r| !feed::fresh(r, now))
                        && edition.iter().any(|r| feed::fresh(r, now)))
            {
                feed::merge(&mut edition, batch.rows, now);
                pending = true;
            }
            if remaining == 0 {
                next_poll = Instant::now() + Duration::from_secs(60);
                last_batch = Some(Instant::now());
                pending |= new_stories;
                app.status = if !online && !edition.is_empty() {
                    "OFFLINE"
                } else {
                    "WORLD EDITION"
                }
                .into();
                eprintln!("daypress: batch finished, {} stories", edition.len());
            }
            if remaining == 0 || app.items.is_empty() && !edition.is_empty() {
                feed::store(&edition, &checks);
            }
            if remaining == 0 && !waiting {
                app.loading = false
            }
            dirty = true;
        }
        if pending
            && !app.settings
            && app.selected.is_none()
            && !motion.tracking()
            && app.scroll <= 0.
            && !motion.moving()
        {
            // Refresh the three picks together, once the whole batch is in.
            let rerank = remaining == 0 && new_stories
                && ranked_at.is_none_or(|t| t.elapsed().as_secs() >= 1800);
            if remaining == 0 { new_stories = false; }
            if rerank { ranked_at = Some(Instant::now()); }
            let pins: Vec<_> = if app.personal && !rerank {
                app.items.iter().take(3).map(|r| r["url"].clone()).collect()
            } else {
                vec![]
            };
            app.items = edition.clone();
            if pins.len() == 3
                && pins
                    .iter()
                    .all(|url| app.items.iter().any(|r| r["url"] == *url))
            {
                for url in pins.iter().rev() {
                    let i = app.items.iter().position(|r| r["url"] == *url).unwrap();
                    let row = app.items.remove(i);
                    app.items.insert(0, row)
                }
            } else {
                app.personal = personal::rank(&mut app.items, &history)
            }
            app.layout();
            pending = false;
            dirty = true;
        }
        motion.resize(app.bottom() - app.top(), app.limit());
        dirty |= motion.step(Instant::now());
        let pos = motion.shown();
        if pos != app.scroll {
            forward = pos > app.scroll;
            dirty = true;
            app.scroll = pos;
        }
        if !app.fades.is_empty() {
            app.fades.retain(|_, t| t.elapsed().as_millis() < 180);
            dirty = true;
        }
        if dirty && focus && !app.settings && restored && allowed && active < 3 {
            let first = app.cards.iter().position(|r| r.y + r.h > app.scroll).unwrap_or(0);
            let end = app.cards.iter().position(|r| r.y > app.scroll + FOOT - TOP)
                .unwrap_or(app.cards.len());
            let ahead = (end..end + 5).take(if forward { 5 } else { 2 });
            let behind = (first.saturating_sub(if forward { 2 } else { 5 })..first).rev();
            let nearby = if forward {
                ahead.chain(behind).collect::<Vec<_>>()
            } else {
                behind.chain(ahead).collect()
            };
            let reader = app.selected.iter().map(|item| (item, true));
            let feed = (first..end).chain(nearby).filter_map(|i| {
                app.items.get(i).map(|item| (item, i >= first && i < end))
            }).take_while(|_| app.selected.is_none());
            for (item, visible) in reader.chain(feed) {
                if active >= 3 || !visible && active >= 2 { break; }
                let url = field(item, "url");
                let k = key(url);
                // A thumbnail is enough for prefetch, never for a visible story.
                // Touch visible originals so prefetch evicts older photos first.
                if visible && app.photos.get(k).is_some() { continue; }
                let cached = app.previews.peek(k).is_some();
                if !visible && (cached || app.photos.peek(k).is_some()) { continue; }
                let src = field(item, "photo");
                let alternate = field(item, "alternate");
                let (src, alternate) = if publisher::image_allowed(src) {
                    (src, alternate)
                } else if publisher::image_allowed(alternate) {
                    (alternate, "")
                } else {
                    continue;
                };
                if !retry.contains_key(k) && inflight.insert(k.to_owned()) {
                    active += 1;
                    load(&updates, url.to_owned(), src.to_owned(), alternate.to_owned(), cached, &save);
                }
            }
        }
        let frame = Instant::now();
        if dirty {
            if let Some(page) = &slide {
                page.draw(&mut canvas);
            } else {
                app.draw(&mut canvas, &f);
            }
            fp::home_indicator(&mut canvas);
            screen.show_all(&canvas);
            dirty = false;
        }
        let animating = slide.as_ref().is_some_and(Slide::moving) || motion.moving() || !app.fades.is_empty();
        let wait = if animating {
            Duration::from_millis(16).saturating_sub(frame.elapsed())
        } else if active > 0 || !restored {
            Duration::from_millis(24)
        } else {
            Duration::from_millis(100)
        };
        let Ok(first) = events.recv_timeout(wait) else {
            continue;
        };
        for e in std::iter::once(first).chain(events.try_iter().take(64)) {
            let now = Instant::now();
            let t = stamp(e.t_us, now);
            let (x, y) = (e.x as f32 / 2., e.y as f32 / 2.);
            if e.kind == device::LIFECYCLE && e.value == device::FOCUS_LOST {
                focus = false;
                if slide.as_ref().is_some_and(|p| !p.moving()) {
                    slide = None;
                }
                drag = None;
                motion.cancel(now);
                continue;
            }
            if e.focus_gained() {
                focus = true;
                if last_batch.is_some_and(|t| t.elapsed().as_secs() >= 60) {
                    next_poll = now;
                    retry.clear();
                }
                touch = now;
                dirty = true;
                drag = None;
                motion.cancel(now);
                continue;
            }
            if e.low_memory() {
                slide = None;
                drag = None;
                motion.cancel(now);
                app.photos.clear();
                reflow = true;
                dirty = true;
                continue;
            }
            if matches!(
                e.kind,
                device::TOUCH_DOWN | device::TOUCH_MOVE | device::TOUCH_UP
            ) {
                touch = now
            }
            if let Some(page) = &mut slide {
                if !page.moving() {
                    if let Some((sx, _, _)) = drag {
                        if e.kind == device::TOUCH_MOVE || e.kind == device::TOUCH_UP {
                            page.drag(x - sx);
                            dirty = true;
                            if e.kind == device::TOUCH_UP {
                                page.settle(x - sx >= 52.);
                                drag = None;
                            }
                        }
                    }
                }
                continue;
            }
            match e.kind {
                device::TOUCH_DOWN => {
                    edge_candidate = app.selected.is_some() && x <= 40.;
                    at_top = app.scroll <= 0.;
                    app.pulling = false;
                    pressed_item =
                        if !app.settings && app.selected.is_none() && (TOP..FOOT).contains(&y) {
                            app.cards
                                .iter()
                                .position(|r| {
                                    x >= r.x
                                        && x < r.x + r.w
                                        && y - TOP + app.scroll >= r.y
                                        && y - TOP + app.scroll < r.y + r.h
                                })
                                .and_then(|i| app.items.get(i).cloned())
                        } else {
                            None
                        };
                    let caught = (app.top()..app.bottom()).contains(&y) && motion.down(y, t, now);
                    drag = Some((x, y, caught));
                }
                device::TOUCH_MOVE => {
                    if let Some((sx, sy, moved)) = &mut drag {
                        if edge_candidate {
                            let dx = x - *sx;
                            let dy = (y - *sy).abs();
                            if dx > 6. && dx > 1.5 * dy {
                                motion.set(app.scroll);
                                let mut page = Slide::capture(&mut app, &f, &canvas);
                                page.drag(dx);
                                slide = Some(page);
                                dirty = true;
                                continue;
                            }
                            if dy > 7. || dx < -7. { edge_candidate = false; }
                        }
                        app.pulling = at_top
                            && app.selected.is_none()
                            && !app.settings
                            && *sy >= TOP
                            && app.scroll <= 0.
                            && y - *sy > 76.
                            && (x - *sx).abs() < y - *sy;
                        *moved |= (y - *sy).abs() > 7. || (x - *sx).abs() > 14.;
                        if (app.top()..app.bottom()).contains(sy) {
                            if motion.tracking() || (y - *sy).abs() > 7. {
                                motion.moved(y, t);
                                dirty = true;
                            } else {
                                motion.sample(y, t);
                            }
                        }
                    }
                }
                device::TOUCH_UP => {
                    let Some((sx, sy, moved)) = drag.take() else {
                        continue;
                    };
                    if (app.top()..app.bottom()).contains(&sy) {
                        if !motion.tracking() && (sy - y).abs() > 7. {
                            motion.moved(y, t);
                        }
                        motion.up(t, now);
                        dirty = true;
                    }
                    if app.pulling && y - sy > 76. {
                        app.pulling = false;
                        motion.cancel(now);
                        motion.set(0.);
                        app.scroll = 0.;
                        app.items = edition.clone();
                        app.personal = personal::rank(&mut app.items, &history);
                        app.layout();
                        pending = false;
                        retry.clear();
                        manual = true;
                        waiting = true;
                        app.loading = true;
                        ranked_at = None;
                        ai = false;
                        dirty = true;
                        continue;
                    }
                    app.pulling = false;
                    let back = (app.settings || edge_candidate)
                        && sx <= 40.
                        && x - sx >= 52.
                        && x - sx > 1.5 * (sy - y).abs();
                    if !back && (moved || (sy - y).abs() > 7. || (sx - x).abs() > 14.) {
                        continue;
                    }
                    if app.settings {
                        if back || (sy < 85. && y < 85. && x < 68.) {
                            app.settings = false;
                            if app.off != prior_off {
                                let _ =
                                    std::fs::write(PREFS, serde_json::to_vec(&app.off).unwrap());
                                cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                                rx = mpsc::channel().1;
                                remaining = 0;
                                pending = false;
                                new_stories = false;
                                ranked_at = None;
                                for name in prior_off.difference(&app.off) {
                                    checks.remove(name);
                                }
                                edition.retain(|i| !app.off.contains(field(i, "source")));
                                feed::store(&edition, &checks);
                                app.items = edition.clone();
                                app.personal = personal::rank(&mut app.items, &history);
                                app.layout();
                                app.scroll = 0.;
                                retry.clear();
                                waiting = true;
                                app.loading = true;
                                ai = false;
                            } else {
                                app.scroll = app.list_scroll;
                            }
                        } else if sy >= TOP {
                            if let Some(&(name, _, _, _)) =
                                sources::ALL.get(((sy - TOP + app.scroll) / 54.) as usize)
                            {
                                if !app.off.remove(name) {
                                    app.off.insert(name.to_owned());
                                }
                            }
                        } else if sy >= 85. && x > 200. {
                            app.off.clear();
                            if x > 278. {
                                app.off.extend(sources::ALL.iter().map(|s| s.0.to_owned()));
                            }
                        }
                    } else if back || (app.selected.is_some() && y < 85. && sy < 85. && x < 65.) {
                        let mut page = Slide::capture(&mut app, &f, &canvas);
                        page.settle(true);
                        slide = Some(page);
                    } else if y < 85. && sy < 85. && x >= 295. {
                        if let Some(item) = &app.selected {
                            if violet::clip::copy(field(item, "url")).is_ok() {
                                app.message = "Link copied".into();
                            }
                        } else {
                            prior_off = app.off.clone();
                            app.list_scroll = app.scroll;
                            app.scroll = 0.;
                            app.settings = true;
                        }
                    } else if app.selected.is_none() && (TOP..FOOT).contains(&sy) {
                        if let Some(item) = pressed_item.take() {
                            app.list_scroll = app.scroll;
                            elapsed = 0.;
                            depth = 0.;
                            app.article(item);
                            if app.selected.is_some() {
                                let mut page = Slide::capture(&mut app, &f, &canvas);
                                page.drag(360.);
                                page.settle(false);
                                slide = Some(page);
                            }
                        }
                    }
                    motion.resize(app.bottom() - app.top(), app.limit());
                    motion.set(app.scroll);
                    dirty = true;
                }
                _ => {}
            }
        }
    }
}
