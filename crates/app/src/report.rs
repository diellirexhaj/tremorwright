//! The report as one page that opens in every browser. The picture lies inside the page.

use crate::app::Spot;
use tremorwright_doctor::{Fault, Known, Signs, Verdict, words};
use tremorwright_engine::{clip::Clip, motion::Motion};

fn base64(b: &[u8]) -> String {
    const L: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    b.chunks(3)
        .flat_map(|c| {
            let v = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
            (0..4).map(move |i| if i <= c.len() { L[(v >> (18 - 6 * i) & 63) as usize] as char } else { '=' })
        })
        .collect()
}

fn safe(t: &str) -> String {
    t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

pub fn page(c: &Clip, px: &[u8], s: &Signs, v: &Verdict, known: &Known, spots: &[Spot], m: Option<&Motion>) -> String {
    let mut png = Vec::new();
    if px.len() == c.w * c.h * 4 {
        let e = image::codecs::png::PngEncoder::new(&mut png);
        let _ = image::ImageEncoder::write_image(e, px, c.w as u32, c.h as u32, image::ExtendedColorType::Rgba8);
    }
    let list = |l: &mut dyn Iterator<Item = String>| l.map(|t| format!("<li>{}</li>", safe(&t))).collect::<String>();
    let why = list(&mut v.reasons.iter().filter(|r| r.1 > 0.25).take(5).map(|r| words::sentence(r.0, s, v, known, true)));
    let against = list(&mut v.reasons.iter().filter(|r| r.1 < -0.25).take(4).map(|r| words::sentence(r.0, s, v, known, false)));
    let todo = if v.unsure { String::new() } else { list(&mut words::advice(v.fault).iter().map(|t| t.to_string())) };
    let limits = list(&mut words::limits(s, known).into_iter());
    let chances: String = Fault::ALL.iter().zip(&v.chances).map(|(f, p)| format!("<tr><td>{}</td><td>{:.0} %</td></tr>", words::name(*f), p * 100.0)).collect();
    let table: String = spots
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let q = m.map_or(0.0, |m| m.quality(p.at[0], p.at[1], p.radius));
            format!("<tr><td>{}</td><td>{}</td><td>{:.0}, {:.0}</td><td>{:.0} %</td></tr>", i + 1, words::role(p.role), p.at[0], p.at[1], q * 100.0)
        })
        .collect();
    let level = s.level.map_or("not known".into(), |l| format!("{:.1} mm/s", l.0));
    let part = |title: &str, items: &str| if items.is_empty() { String::new() } else { format!("<h2>{title}</h2><ul>{items}</ul>") };
    format!(
        r#"<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width"><title>Tremorwright report</title>
<style>body{{font:16px/1.5 Bahnschrift,"DIN Alternate",sans-serif;max-width:900px;margin:32px auto;padding:0 20px;color:#1b1f1f;background:#fff}}h1{{font-size:30px;margin:18px 0 4px}}h2{{font-size:19px;margin:24px 0 4px}}img{{width:100%}}table{{border-collapse:collapse}}td,th{{border-bottom:1px solid #cfd4d2;padding:3px 18px 3px 0;text-align:left}}small{{color:#66706c}}</style>
<img alt="The film, original on the left, movement enlarged on the right" src="data:image/png;base64,{img}">
<h1>{head}</h1><p>{meaning}</p>
<table><tr><td>Film</td><td>{name}, {n} pictures, {fps:.2} each second</td></tr><tr><td>Speed</td><td>{rpm:.0} turns per minute</td></tr><tr><td>Strongest movement</td><td>{level}</td></tr></table>
{why}{against}{todo}<h2>All causes</h2><table>{chances}</table>
<h2>Spots</h2><table><tr><th></th><th>On</th><th>Place in pixels</th><th>Can be measured</th></tr>{table}</table>{limits}
<p><small>Made with Tremorwright. The diagnosis was learned from simulated machines. It is a hint for a closer look and not a safety check.</small></p></html>"#,
        img = base64(&png),
        head = safe(&words::headline(s, v)),
        meaning = if v.unsure { "" } else { words::meaning(v.fault) },
        name = safe(&c.name),
        n = c.len(),
        fps = c.fps,
        rpm = s.speed * 60.0,
        why = part("Why", &why),
        against = part("What speaks against it", &against),
        todo = part("What to do", &todo),
        limits = part("What this film cannot show", &limits),
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn letters() {
        assert_eq!(super::base64(b"machine"), "bWFjaGluZQ==");
        assert_eq!(super::base64(b"motors"), "bW90b3Jz");
    }
}
