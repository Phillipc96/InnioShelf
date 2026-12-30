// Text-only EPUB. Never extract archive paths, load linked resources or run markup.
use super::Result;
use std::{collections::HashMap, io::Read};
fn num(b: &[u8], p: usize, n: usize) -> Option<usize> {
    Some(
        b.get(p..p.checked_add(n)?)?
            .iter()
            .rev()
            .fold(0usize, |v, x| v * 256 + *x as usize),
    )
}
fn archive(b: &[u8]) -> Option<HashMap<&str, (usize, &[u8])>> {
    let end = b.windows(4).rposition(|w| w == b"PK\x05\x06")?;
    let mut p = num(b, end + 16, 4)?;
    let mut files = HashMap::new();
    let count = num(b, end + 10, 2)?;
    if count > 8192 || p >= end {
        return None;
    }
    for _ in 0..count {
        if b.get(p..p + 4)? != b"PK\x01\x02" {
            return None;
        }
        let len = num(b, p + 28, 2)?;
        let name = std::str::from_utf8(b.get(p + 46..p + 46 + len)?).ok()?;
        let start = num(b, p + 42, 4)?;
        if start >= end {
            return None;
        }
        let data = start + 30 + num(b, start + 26, 2)? + num(b, start + 28, 2)?;
        let size = num(b, p + 20, 4)?;
        let bytes = b.get(data..data.checked_add(size)?)?;
        files.insert(name, (num(b, p + 10, 2)?, bytes));
        p += 46 + len + num(b, p + 30, 2)? + num(b, p + 32, 2)?;
        if p > end {
            return None;
        }
    }
    Some(files)
}
fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    for (p, _) in tag.match_indices(name) {
        if !tag[..p].ends_with(char::is_whitespace) {
            continue;
        }
        let Some(t) = tag[p + name.len()..].trim_start().strip_prefix('=') else {
            continue;
        };
        let t = t.trim_start();
        let quote = t.chars().next()?;
        if matches!(quote, '\'' | '"') {
            return t[1..].split(quote).next();
        }
    }
    None
}
pub(super) fn plain(html: &str, out: &mut String) {
    let mut hidden = false;
    for chunk in html.split('<') {
        let Some((tag, text)) = chunk.split_once('>') else {
            continue;
        };
        let name = tag
            .split_whitespace()
            .next()
            .unwrap_or("")
            .trim_end_matches('/')
            .to_ascii_lowercase();
        match name.as_str() {
            "head" | "script" | "style" => hidden = true,
            "/head" | "/script" | "/style" => hidden = false,
            "br" | "/p" | "/div" | "/li" | "/h1" | "/h2" | "/h3"
                if !hidden && !out.ends_with('\n') =>
            {
                out.push('\n')
            }
            _ => {}
        }
        if hidden {
            continue;
        }
        let text = text
            .replace("&nbsp;", " ")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&apos;", "'")
            .replace("&amp;", "&");
        for c in text.chars() {
            if !c.is_whitespace() {
                out.push(c);
            } else if !out.ends_with(char::is_whitespace) {
                out.push(' ');
            }
        }
    }
    out.push('\n');
}
fn decode(b: &[u8]) -> Option<String> {
    let files = archive(b)?;
    let mut left = 24 * 1024 * 1024usize;
    let mut read = |path: &str| -> Option<String> {
        let &(method, data) = files.get(path)?;
        let cap = left.min(4 * 1024 * 1024);
        let mut text = String::new();
        match method {
            0 if data.len() <= cap => text.push_str(std::str::from_utf8(data).ok()?),
            8 => {
                flate2::read::DeflateDecoder::new(data)
                    .take((cap + 1) as u64)
                    .read_to_string(&mut text)
                    .ok()?;
            }
            _ => return None,
        }
        if text.len() > cap {
            return None;
        }
        left -= text.len();
        Some(text)
    };
    let container = read("META-INF/container.xml")?;
    let opf = container
        .split('<')
        .find_map(|t| attr(t.split('>').next()?, "full-path"))?;
    let package = read(opf)?;
    let prefix = opf.rsplit_once('/').map_or("", |(p, _)| p);
    let mut map = HashMap::new();
    let mut order = vec![];
    for chunk in package.split('<') {
        let Some((tag, _)) = chunk.split_once('>') else {
            continue;
        };
        match tag.split_whitespace().next()?.rsplit(':').next()? {
            "item" => {
                if let (Some(id), Some(href)) = (attr(tag, "id"), attr(tag, "href")) {
                    map.insert(id, href);
                }
            }
            "itemref" => order.push(attr(tag, "idref")?),
            _ => {}
        }
    }
    let mut out = String::new();
    if order.len() > 4096 {
        return None;
    }
    for id in order {
        let href = map
            .get(id)?
            .split('#')
            .next()?
            .replace("%20", " ")
            .replace("&amp;", "&");
        let mut path: Vec<_> = prefix.split('/').filter(|s| !s.is_empty()).collect();
        for part in href.split('/') {
            match part {
                "" | "." => {}
                ".." => {
                    path.pop()?;
                }
                s => path.push(s),
            }
        }
        let html = read(&path.join("/"))?;
        plain(&html, &mut out);
    }
    (!out.trim().is_empty()).then_some(out)
}
pub(super) fn parse(bytes: &[u8]) -> Result<String> {
    decode(bytes).ok_or("Unsupported or damaged EPUB")
}
#[test]
fn markup_is_inert() {
    let mut s = String::new();
    plain(
        "<head><title>Skip</title></head><p>A &amp; B</p><script>skip()</script><p>C</p>",
        &mut s,
    );
    assert_eq!(s.trim(), "A & B\nC");
    assert!(parse(b"not zip").is_err());
}
