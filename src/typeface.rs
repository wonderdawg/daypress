use fontdue::{Font, FontSettings, Metrics};
use std::{cell::RefCell, collections::HashMap};
use violet::Canvas;
type Cache = HashMap<(u8, char), (Metrics, Vec<u8>)>;
pub struct Type {
    font: Font,
    cache: RefCell<Cache>,
}
impl Type {
    pub fn new(bytes: &'static [u8]) -> Self {
        Self {
            font: Font::from_bytes(bytes, FontSettings::default()).unwrap(),
            cache: Default::default(),
        }
    }
    pub fn width(&self, s: &str, sz: u8) -> f32 {
        s.chars()
            .map(|c| self.font.metrics(c, sz as f32 * 2.).advance_width.round())
            .sum::<f32>()
            / 2.
    }
    pub fn wrap(&self, s: &str, sz: u8, w: f32) -> Vec<String> {
        let mut out = vec![];
        let mut line = String::new();
        let mut width = 0.;
        for word in s.split_whitespace() {
            let space = self.width(" ", sz);
            if !line.is_empty() && width + space + self.width(word, sz) > w {
                out.push(std::mem::take(&mut line));
                width = 0.;
            }
            if !line.is_empty() {
                line.push(' ');
                width += space
            }
            for ch in word.chars() {
                let dx = self.font.metrics(ch, sz as f32 * 2.).advance_width.round() / 2.;
                if width + dx > w && !line.is_empty() {
                    out.push(std::mem::take(&mut line));
                    width = 0.
                }
                line.push(ch);
                width += dx;
            }
        }
        if !line.is_empty() {
            out.push(line)
        }
        out
    }
    pub fn ink(&self, c: &mut Canvas, s: &str, x: f32, y: f32, sz: u8, color: u32) {
        let mut cache = self.cache.borrow_mut();
        let mut cursor = (x * 2.).round() as i32;
        for ch in s.chars() {
            let (m, a) = cache
                .entry((sz, ch))
                .or_insert_with(|| self.font.rasterize(ch, sz as f32 * 2.));
            let top = (y * 2.).round() as i32 + sz as i32 * 2 - m.height as i32 - m.ymin;
            if m.width > 0 {
                for (i, row) in a.chunks(m.width).enumerate() {
                    c.blend_row(cursor + m.xmin, top + i as i32, row, color)
                }
            }
            cursor += m.advance_width.round() as i32;
        }
    }
}
