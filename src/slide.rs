use super::{Canvas, Instant, Reader, Typography};

// The reader stays selected until a return actually finishes. Snapshot both
// pages once so dragging never has to lay out text or rescale the photos.
pub struct Slide {
    feed: Canvas,
    article: Canvas,
    offset: f32,
    tween: Option<(Instant, f32, f32)>,
}

impl Slide {
    pub fn capture(app: &mut Reader, f: &Typography, screen: &Canvas) -> Self {
        let mut feed = Canvas::new(screen.w, screen.h);
        let mut article = Canvas::new(screen.w, screen.h);
        app.draw(&mut article, f);
        let selected = app.selected.take();
        let scroll = app.scroll;
        app.scroll = app.list_scroll.min(app.limit());
        app.draw(&mut feed, f);
        app.scroll = scroll;
        app.selected = selected;
        Self { feed, article, offset: 0., tween: None }
    }

    pub fn drag(&mut self, distance: f32) {
        self.offset = (distance / 360.).clamp(0., 1.);
    }

    pub fn settle(&mut self, back: bool) {
        self.tween = Some((Instant::now(), self.offset, if back { 1. } else { 0. }));
    }

    pub fn moving(&self) -> bool {
        self.tween.is_some()
    }

    // Some(true) commits the return. Some(false) leaves the article open.
    pub fn step(&mut self) -> Option<bool> {
        let (start, from, to) = self.tween?;
        let duration = 0.10 + 0.17 * (to - from).abs();
        let t = start.elapsed().as_secs_f32() / duration;
        if t >= 1. || from == to {
            return Some(to == 1.);
        }
        self.offset = to + (from - to) * (1. - t).powi(3);
        None
    }

    pub fn draw(&self, out: &mut Canvas) {
        let w = out.w;
        let edge = (self.offset * w as f32).round() as usize;
        let shift = (w - edge) / 5;
        let shadow = edge.min(32);
        for y in 0..out.h {
            let i = y * w;
            let row = &mut out.px[i..i + w];
            row[..edge].copy_from_slice(&self.feed.px[i + shift..i + shift + edge]);
            row[edge..].copy_from_slice(&self.article.px[i..i + w - edge]);
            for (j, px) in row[edge - shadow..edge].iter_mut().rev().enumerate() {
                let a = ((32 - j).pow(2) as f32 * 0.05 * (1. - self.offset)) as u32;
                let k = 256 - a;
                let rb = ((*px & 0xff00ff) * k >> 8) & 0xff00ff;
                let g = ((*px & 0xff00) * k >> 8) & 0xff00;
                *px = 0xff000000 | rb | g;
            }
        }
    }
}
