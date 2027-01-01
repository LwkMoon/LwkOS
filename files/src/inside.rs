//! Looks for words inside files: plain text, documents and, where the tool for
//! it is there, PDFs. Only what can be read quickly.

use std::io::Read;
use std::path::Path;

/// Larger files are not read.
const MOST: u64 = 8 * 1024 * 1024;

const TEXT: [&str; 52] = [
    "txt", "md", "markdown", "log", "csv", "tsv", "json", "xml", "yml", "yaml", "toml", "ini", "cfg", "conf", "html", "htm", "css",
    "scss", "js", "mjs", "ts", "tsx", "jsx", "svelte", "vue", "rs", "py", "c", "h", "cpp", "hpp", "cs", "java", "kt", "go", "rb",
    "php", "lua", "sh", "bash", "ps1", "bat", "sql", "tex", "srt", "vtt", "qml", "gradle", "svg", "ics", "vcf", "rst",
];

enum Kind {
    Text,
    /// A zip with the words in one of these files.
    Packed(&'static str),
    Pdf,
}

fn kind(name: &str) -> Option<Kind> {
    let (_, ext) = name.rsplit_once('.')?;
    match ext {
        "docx" => Some(Kind::Packed("word/document.xml")),
        "xlsx" => Some(Kind::Packed("xl/sharedStrings.xml")),
        "pptx" => Some(Kind::Packed("ppt/slides/slide*.xml")),
        "odt" | "ods" | "odp" => Some(Kind::Packed("content.xml")),
        "pdf" => Some(Kind::Pdf),
        _ => TEXT.contains(&ext).then_some(Kind::Text),
    }
}

/// Is it worth opening? The name is in small letters.
pub fn readable(name: &str, size: u64) -> bool {
    size > 0
        && match kind(name) {
            Some(Kind::Text) => size <= MOST,
            // These need programs that Windows does not have.
            Some(_) => cfg!(not(windows)) && size <= 8 * MOST,
            None => false,
        }
}

/// Does the file have these words? They are in small letters already.
pub fn has(path: &Path, name: &str, words: &str) -> bool {
    let text = match kind(name) {
        Some(Kind::Text) => std::fs::read(path).ok(),
        Some(Kind::Packed(part)) => say("unzip", |c| c.arg("-p").arg(path).arg(part)).map(|t| without_tags(&t)),
        Some(Kind::Pdf) => say("pdftotext", |c| c.args(["-q", "-l", "80"]).arg(path).arg("-")),
        None => None,
    };
    // Lines end anywhere in a document, and words go on after them.
    text.is_some_and(|t| String::from_utf8_lossy(&t).to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ").contains(words))
}

fn say(tool: &str, with: impl FnOnce(&mut std::process::Command) -> &mut std::process::Command) -> Option<Vec<u8>> {
    use std::process::Stdio;
    let mut command = std::process::Command::new(tool);
    with(&mut command).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut child = command.spawn().ok()?;
    let mut text = Vec::new();
    // Something small can unpack into something endless.
    let _ = child.stdout.take()?.take(4 * MOST).read_to_end(&mut text);
    let _ = child.kill();
    let _ = child.wait();
    Some(text)
}

/// A new paragraph is a new line, and everything else between < and > goes.
fn without_tags(xml: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(xml.len() / 2);
    let mut rest = xml;
    while let Some(at) = rest.iter().position(|b| *b == b'<') {
        out.extend_from_slice(&rest[..at]);
        let tag = &rest[at..];
        if [&b"</w:p>"[..], b"</text:p", b"</a:p>", b"</si>", b"<w:tab", b"<w:br"].iter().any(|t| tag.starts_with(t)) {
            out.push(b'\n');
        }
        let Some(end) = tag.iter().position(|b| *b == b'>') else { return out };
        rest = &tag[end + 1..];
    }
    out.extend_from_slice(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_words_in_text() {
        let file = std::env::temp_dir().join(format!("lwk-inside-{}.txt", std::process::id()));
        std::fs::write(&file, "Dear moon,\nthe Rent is\n  due on Friday.").unwrap();
        assert!(has(&file, "a.txt", "rent is due"));
        assert!(!has(&file, "a.txt", "monday") && !has(&file, "a.png", "rent"));
        let _ = std::fs::remove_file(&file);
        assert!(!has(&file, "a.txt", "rent"));
    }

    #[test]
    fn only_what_can_be_read() {
        assert!(readable("notes.md", 10) && !readable("notes.md", 0) && !readable("notes.md", MOST + 1));
        assert!(!readable("film.mp4", 10) && !readable("makefile", 10));
        assert_eq!(readable("letter.docx", 10), cfg!(not(windows)));
    }

    #[test]
    fn documents_lose_their_tags() {
        let xml = b"<w:p><w:r><w:t>Rent </w:t></w:r><w:t>due</w:t></w:p><w:p><w:t>Friday</w:t></w:p>";
        assert_eq!(without_tags(xml), b"Rent due\nFriday\n");
        assert_eq!(without_tags(b"a<b"), b"a");
    }
}
