use super::{Value, field, publisher};
use violet::time;
fn date(s: &str) -> Option<i64> {
    let parts: Vec<_> = s.split_whitespace().collect();
    let [_, d, m, y, hms, offset] = parts.as_slice() else {
        return None;
    };
    let month = "Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec"
        .split_whitespace()
        .position(|x| x == *m)? as u32
        + 1;
    let mut h = hms.split(':').map(|v| v.parse::<i64>().ok());
    let shift = match *offset {
        "GMT" | "UTC" | "+0000" => 0,
        v => {
            let n = v.parse::<i64>().ok()?;
            n / 100 * 3600 + n % 100 * 60
        }
    };
    Some(
        time::days_from_civil(y.parse().ok()?, month, d.parse().ok()?) * 86400
            + h.next()?? * 3600
            + h.next()?? * 60
            + h.next()??
            - shift,
    )
}
pub fn valid(item: &Value) -> bool {
    item["readableEdition"] == 1
        && item["paragraphs"].as_array().is_some_and(|v| {
            !v.is_empty()
                && v.iter()
                    .all(|p| p.as_str().is_some_and(|t| !t.trim().is_empty()))
        })
}
pub fn store(rows: &[Value], checked: &Checks) -> bool {
    let data =
        serde_json::json!({"items":rows,"checked":checked,"updated":violet::time::now_utc()});
    std::fs::write(super::SAVED, data.to_string()).is_ok()
}
use super::sources::ALL;
use std::collections::HashSet;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
pub type Disabled = HashSet<String>;
pub fn allowed(url: &str) -> bool {
    let Some((host, _)) = url.strip_prefix("https://").and_then(|s| s.split_once('/')) else {
        return false;
    };
    ALL.iter().any(|x| x.3.contains(&host))
}
fn tag<'a>(s: &'a str, n: &str) -> Option<&'a str> {
    let v = s
        .split(&format!("<{n}"))
        .skip(1)
        .find(|t| t.starts_with([' ', '>']))?
        .split_once('>')?
        .1
        .split_once(&format!("</{n}>"))?
        .0
        .trim();
    Some(
        v.strip_prefix("<![CDATA[")
            .and_then(|x| x.strip_suffix("]]>"))
            .unwrap_or(v),
    )
}
fn date_iso(s: &str) -> Option<i64> {
    let mut t = s.get(..19)?.split(['-', 'T', ':', ' ']);
    let mut n = || t.next()?.parse::<i64>().ok();
    let base = time::days_from_civil(n()? as _, n()? as _, n()? as _) * 86400
        + n()? * 3600
        + n()? * 60
        + n()?;
    let offset = s
        .get(19..)?
        .trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    if offset == "Z" || offset.is_empty() {
        return Some(base);
    }
    let adj =
        offset.get(1..3)?.parse::<i64>().ok()? * 3600 + offset.get(4..6)?.parse::<i64>().ok()? * 60;
    Some(if offset.starts_with('-') {
        base + adj
    } else {
        base - adj
    })
}
fn parse(xml: &str, id: usize) -> Vec<Value> {
    let (source, _, cat, hosts) = ALL[id];
    let el = if xml.contains("<entry>") || xml.contains("<entry ") {
        "entry"
    } else {
        "item"
    };
    xml.split(&format!("<{el}")).skip(1).filter_map(|raw|{
 if !raw.starts_with(['>',' ']){return None}
 let s=raw.split_once(&format!("</{el}>"))?.0;
 let link=if el=="entry"{s.split("<link ").skip(1).filter_map(|t|{let a=t.split_once('>')?.0;if a.contains("rel=")&&!a.contains("alternate"){return None}a.split_once("href=\"")?.1.split_once('"').map(|v|v.0)}).next()?}else{tag(s,"link")?};
 let url=publisher::unescape(link);
 let host=url.strip_prefix("https://")?.split_once('/')?.0;
 if !hosts.contains(&host)||url.len()>1500{return None}
 let title=publisher::unescape(tag(s,"title")?);
 if title.is_empty()||title.len()>600{return None}
 let d=tag(s,"pubDate").or_else(||tag(s,"published")).or_else(||tag(s,"updated")).or_else(||tag(s,"dc:date"))?;
 let published=date(d).or_else(||date_iso(d))?;
 let section=tag(s,"category").map(publisher::unescape).filter(|v|!v.is_empty()&&v.len()<25).unwrap_or_else(||cat.split(" &").next().unwrap().into());
 let photo=["media:content", "media:thumbnail", "enclosure"].into_iter().find_map(|tag|{
     s.split(&format!("<{tag}")).skip(1).filter_map(|t|{
         let attrs=t.split_once('>')?.0;
         if publisher::attr(attrs,"type").is_some_and(|v| !v.starts_with("image/")) {return None}
         let url=publisher::unescape(publisher::attr(attrs,"url")?);
         publisher::image_allowed(&url).then_some(url)
     }).last()
 }).unwrap_or_default();
 Some(serde_json::json!({"source":source,"title":title,"published":published,"url":url,"section":section,"photo":photo}))
 }).take(12).collect()
}
pub type Checks = std::collections::BTreeMap<String, i64>;
const DAY: i64 = 86400;
const BATCH: usize = 6;
// Negative timestamps are failed attempts. Rotate them behind untouched
// outlets but retry earlier than a successful check.
pub fn due(off: &Disabled, checks: &Checks, now: i64, manual: bool) -> Vec<usize> {
    let mut ids: Vec<_> = (0..ALL.len())
        .filter(|&i| {
            let name = ALL[i].0;
            let last = checks.get(name).copied().unwrap_or_default();
            !off.contains(name)
                && (last == 0
                    || now < last.saturating_abs()
                    || now.saturating_sub(last.saturating_abs())
                        >= if manual { 60 } else if last < 0 { 180 } else { 1800 })
        })
        .collect();
    ids.sort_by_key(|&i| {
        (
            checks
                .get(ALL[i].0)
                .copied()
                .unwrap_or_default()
                .saturating_abs(),
            match ALL[i].0 {
                "BBC News" => 0,
                "The Guardian" => 1,
                "Pirate Wires" => 2,
                "ZeroHedge" => 3,
                _ => 4 + (i * 37) % ALL.len(),
            },
        )
    });
    // Keep four rotation slots even when the two daily feeds are due.
    ids.sort_by_key(|&i| !matches!(ALL[i].0, "BBC News" | "The Guardian"));
    ids.truncate(BATCH);
    ids
}
pub fn fresh(row: &Value, now: i64) -> bool {
    row["published"]
        .as_i64()
        .is_some_and(|t| t > now - 2 * DAY && t <= now + 300)
}
pub fn expire(rows: &mut Vec<Value>, now: i64) {
    // Preserve the last edition if there is nothing newer to replace it.
    if rows.iter().any(|r| fresh(r, now)) {
        rows.retain(|r| fresh(r, now))
    }
}
pub fn merge(rows: &mut Vec<Value>, new: Vec<Value>, now: i64) {
    for row in new {
        if !fresh(&row, now) || !valid(&row) {
            continue;
        }
        rows.retain(|x| x["url"] != row["url"] && x["title"] != row["title"]);
        rows.push(row)
    }
    expire(rows, now);
    trim(rows);
}
pub struct ResultSet {
    pub id: usize,
    pub online: bool,
    pub rows: Vec<Value>,
}
pub fn start(
    old: &[Value],
    ids: Vec<usize>,
    tx: std::sync::mpsc::Sender<ResultSet>,
) -> Arc<AtomicBool> {
    let stop = Arc::new(AtomicBool::new(false));
    let jobs = Arc::new(std::sync::Mutex::new(ids.into_iter()));
    let cache = Arc::new(
        old.iter()
            .map(|r| {
                (
                    field(r, "url").to_owned(),
                    (field(r, "title").to_owned(), r["published"].clone()),
                )
            })
            .collect::<std::collections::HashMap<_, _>>(),
    );
    for _ in 0..2 {
        let (jobs, out, cancel, cache) = (jobs.clone(), tx.clone(), stop.clone(), cache.clone());
        std::thread::spawn(move || {
            while !cancel.load(Ordering::Relaxed) {
                let Some(id) = jobs.lock().unwrap().next() else {
                    break;
                };
                let rows = publisher::fetch(ALL[id].1, 3_500_000)
                    .map(|bytes| parse(&String::from_utf8_lossy(&bytes), id))
                    .unwrap_or_default();
                let mut batch = ResultSet {
                    id,
                    online: !rows.is_empty(),
                    rows: vec![],
                };
                let now = time::now_utc();
                let mut tried = 0;
                for mut row in rows.into_iter().filter(|r| fresh(r, now)) {
                    if cancel.load(Ordering::Relaxed) {
                        return;
                    }
                    let url = field(&row, "url");
                    if cache.get(url).is_some_and(|(title, t)| {
                        title == field(&row, "title") && t == &row["published"]
                    }) {
                        continue;
                    }
                    if tried == 4 { break; }
                    tried += 1;
                    let Some((text, photo)) = publisher::read(url) else {
                        continue;
                    };
                    if text.iter().map(String::len).sum::<usize>() > 64000 {
                        continue;
                    }
                    row["paragraphs"] = serde_json::json!(text);
                    row["readableEdition"] = 1.into();
                    if !photo.is_empty() && photo != field(&row, "photo") {
                        row["alternate"] = row["photo"].take();
                        row["photo"] = photo.into()
                    }
                    batch.rows.push(row);
                    if batch.rows.len() == 2 {
                        break;
                    }
                }
                eprintln!("daypress: {} parsed={} tried={} added={}", ALL[id].0, batch.online, tried, batch.rows.len());
                if cancel.load(Ordering::Relaxed) || out.send(batch).is_err() {
                    return;
                }
            }
        });
    }
    stop
}
pub fn trim(rows: &mut Vec<Value>) {
    rows.sort_by_key(|x| std::cmp::Reverse(x["published"].as_i64().unwrap_or(0)));
    let mut bytes = 0;
    rows.retain(|x| {
        let size = x["paragraphs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p.as_str().unwrap().len())
            .sum::<usize>();
        if bytes + size > 1_600_000 {
            return false;
        }
        bytes += size;
        true
    });
    rows.truncate(150);
}
