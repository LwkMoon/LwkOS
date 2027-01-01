//! Everything there is to get on a page, and the files of a model on Hugging Face.

use crate::{fetch, names};
use serde_json::{Value, json};

/// Attributes that carry an address.
const HOLD: [&str; 8] = ["href", "src", "data-src", "data-original", "data-full", "data-lazy-src", "poster", "content"];

/// The links on a page, as full addresses, with what they are.
pub fn page(url: &str) -> Result<Value, String> {
    let (html, at) = fetch::text(url, &[], 12 << 20)?;
    let title = between(&html, "<title", "</title>").and_then(|t| t.split_once('>')).map(|t| decode(t.1.trim())).unwrap_or_default();
    let list: Vec<Value> = links(&html, &at)
        .into_iter()
        .map(|u| json!({ "url": u, "name": names::of_url(&u), "kind": names::kind(&names::of_url(&u)) }))
        .collect();
    Ok(json!({ "kind": "page", "title": title, "site": names::host(&at), "list": list }))
}

fn between<'a>(text: &'a str, a: &str, b: &str) -> Option<&'a str> {
    let from = text.find(a)? + a.len();
    Some(&text[from..from + text[from..].find(b)?])
}

/// Only what is a file: a page full of other pages helps nobody.
fn links(html: &str, at: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let base = between(html, "<base href=\"", "\"").and_then(|b| join(at, &decode(b))).unwrap_or_else(|| at.to_string());
    let mut add = |raw: &str| {
        if let Some(u) = join(&base, decode(raw.trim()).as_str()) {
            if names::kind(&names::of_url(&u)) != "other" && !out.contains(&u) && out.len() < 3000 {
                out.push(u);
            }
        }
    };
    for tag in html.split('<').skip(1) {
        let tag = tag.split('>').next().unwrap_or("");
        let mut rest = tag;
        while let Some(i) = rest.find('=') {
            let key = rest[..i].trim_end().rsplit(|c: char| c.is_whitespace() || c == '"' || c == '\'').next().unwrap_or("").to_lowercase();
            let value = rest[i + 1..].trim_start();
            let (value, after) = match value.chars().next() {
                Some(q @ ('"' | '\'')) => value[1..].split_once(q).unwrap_or((&value[1..], "")),
                _ => value.split_once(char::is_whitespace).unwrap_or((value, "")),
            };
            if HOLD.contains(&key.as_str()) {
                add(value);
            } else if key == "srcset" || key == "data-srcset" {
                // The largest one is enough.
                let best = value.split(", ").filter_map(|s| {
                    let mut w = s.split_whitespace();
                    Some((w.next()?, w.next().and_then(|n| n.trim_end_matches(['w', 'x']).parse::<f64>().ok()).unwrap_or(1.0)))
                });
                if let Some((u, _)) = best.max_by(|a, b| a.1.total_cmp(&b.1)) {
                    add(u);
                }
            }
            rest = after;
        }
    }
    out
}

fn decode(text: &str) -> String {
    text.replace("&amp;", "&").replace("&#38;", "&").replace("&quot;", "\"").replace("&#39;", "'").replace("&lt;", "<").replace("&gt;", ">")
}

/// The full address of a link on the page at `base`.
fn join(base: &str, link: &str) -> Option<String> {
    let link = link.split('#').next()?.trim();
    if link.is_empty() {
        return None;
    }
    if let Some((scheme, _)) = link.split_once(':').filter(|(s, _)| !s.contains(['/', '?', '.']) && s.len() > 1) {
        return ["http", "https", "ftp"].contains(&scheme.to_lowercase().as_str()).then(|| link.to_string());
    }
    let (scheme, rest) = base.split_once("://")?;
    if let Some(far) = link.strip_prefix("//") {
        return Some(format!("{scheme}://{far}"));
    }
    let bare = rest.split(['?', '#']).next()?;
    let (host, way) = bare.split_once('/').unwrap_or((bare, ""));
    if let Some(top) = link.strip_prefix('/') {
        return Some(format!("{scheme}://{host}/{}", climb("", top)));
    }
    if link.starts_with('?') {
        return Some(format!("{scheme}://{host}/{way}{link}"));
    }
    Some(format!("{scheme}://{host}/{}", climb(way.rsplit_once('/').map_or("", |w| w.0), link)))
}

fn climb(from: &str, link: &str) -> String {
    let (way, ask) = link.split_once('?').map_or((link, None), |w| (w.0, Some(w.1)));
    let mut all: Vec<&str> = from.split('/').filter(|p| !p.is_empty()).collect();
    for bit in way.split('/') {
        match bit {
            "" | "." => {}
            ".." => drop(all.pop()),
            b => all.push(b),
        }
    }
    all.join("/") + &ask.map_or(String::new(), |a| format!("?{a}"))
}

/// "https://huggingface.co/someone/model/tree/main/folder" is someone/model, main, folder.
fn model(url: &str) -> Option<(String, String, String)> {
    let way = url.split(['?', '#']).next()?.strip_prefix("https://huggingface.co/")?;
    let mut bits = way.trim_end_matches('/').split('/');
    let (mut who, mut what, mut set) = (bits.next()?, bits.next()?, "");
    if who == "datasets" {
        (set, who, what) = ("datasets/", what, bits.next()?);
    }
    if ["docs", "blog", "spaces", "papers", "models", "api"].contains(&who) {
        return None;
    }
    let (branch, folder) = match bits.next() {
        Some("tree") => (bits.next().unwrap_or("main").to_string(), bits.collect::<Vec<_>>().join("/")),
        None => ("main".into(), String::new()),
        Some(_) => return None,
    };
    Some((format!("{set}{who}/{what}"), branch, folder))
}

/// All files of a model, with what each of them must add up to.
pub fn hug(url: &str) -> Option<Result<Value, String>> {
    let (name, branch, folder) = model(url)?;
    let kind = if name.starts_with("datasets/") { "" } else { "models/" };
    let ask = format!("https://huggingface.co/api/{kind}{name}/tree/{branch}/{folder}?recursive=true");
    let files = |text: &str| -> Option<Vec<Value>> {
        let list: Vec<Value> = serde_json::from_str(text).ok()?;
        let one = |f: &Value| {
            let path = f["path"].as_str().filter(|_| f["type"] == "file")?;
            Some(
                json!({ "url": format!("https://huggingface.co/{name}/resolve/{branch}/{path}"), "name": path, "size": f["size"], "sha": f["lfs"]["oid"].as_str().unwrap_or(""), "kind": "other" }),
            )
        };
        Some(list.iter().filter_map(one).collect())
    };
    Some(fetch::text(&ask, &[], 16 << 20).and_then(|(text, _)| {
        let list = files(&text).filter(|l| !l.is_empty()).ok_or("There are no files in it.")?;
        Ok(json!({ "kind": "model", "title": name, "site": "huggingface.co", "list": list }))
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_put_together() {
        let at = "https://a.de/x/y.html?q=1";
        for (link, full) in [
            ("b.zip", Some("https://a.de/x/b.zip")),
            ("/b.zip", Some("https://a.de/b.zip")),
            ("../../b.zip?v=../2", Some("https://a.de/b.zip?v=../2")),
            ("//c.de/b.zip", Some("https://c.de/b.zip")),
            ("?p=2", Some("https://a.de/x/y.html?p=2")),
            ("HTTP://c.de/z", Some("HTTP://c.de/z")),
            ("javascript:x()", None),
            ("data:image/png;base64,xx", None),
            ("#top", None),
        ] {
            assert_eq!(join(at, link).as_deref(), full, "{link}");
        }
        assert_eq!(join("https://a.de", "b.zip").as_deref(), Some("https://a.de/b.zip"));
    }

    #[test]
    fn finds_the_files_of_a_page() {
        let html = r#"<html><title>My &amp; moon</title><a href="one.pdf">1</a><a class='x' href='/two.zip?a=1&amp;b=2'>2</a><a href=about.html>no</a>
            <img src="s.jpg" srcset="s.jpg 320w, large.jpg 1600w"><video poster="p.png"><source src="//c.de/m.mp4"></video><a href="one.pdf#page=3">again</a>"#;
        assert_eq!(
            links(html, "https://a.de/d/"),
            [
                "https://a.de/d/one.pdf",
                "https://a.de/two.zip?a=1&b=2",
                "https://a.de/d/s.jpg",
                "https://a.de/d/large.jpg",
                "https://a.de/d/p.png",
                "https://c.de/m.mp4"
            ]
        );
        assert!(links("<a href=\"x", "https://a.de").is_empty());
    }

    #[test]
    fn knows_a_model() {
        let of = |u| model(u).map(|m| format!("{} {} {}", m.0, m.1, m.2));
        assert_eq!(of("https://huggingface.co/a/b").as_deref(), Some("a/b main "));
        assert_eq!(of("https://huggingface.co/datasets/a/b/tree/v2/c/d/").as_deref(), Some("datasets/a/b v2 c/d"));
        assert!(
            of("https://huggingface.co/a/b/resolve/main/x.bin").is_none()
                && of("https://huggingface.co/docs/hub").is_none()
                && of("https://x.de/a/b").is_none()
        );
    }
}
