// ears MODEL VAD plain|names FILES: what it makes of each recording, and how long that took
use std::time::Instant;
use tinyasr::{Event, Models, Options, Session, Transcription, Word};
const NAMES: [&str; 12] = ["LwkOS", "LwkStore", "Opera GX", "Spotify", "Discord", "VS Code", "Minecraft", "Claude", "Lowkey", "WhatsApp", "Wi-Fi", "Chrome"];
fn text(words: &[Word]) -> String {
    words.iter().map(|w| if w.join { w.text.clone() } else { format!(" {}", w.text) }).collect()
}
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let lang = std::env::var("EARS_LANG").unwrap_or("en".into());
    let t = Instant::now();
    let mut m = Models::load_file(&a[0], &a[1]).expect("models");
    m.set_threads(2);
    eprintln!("loaded in {} ms, languages {:?}", t.elapsed().as_millis(), m.langs());
    for file in &a[3..] {
        let raw = std::fs::read(file).unwrap();
        let x: Vec<f32> = raw[44..].chunks_exact(2).map(|b| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32768.0).collect();
        let t = Instant::now();
        let mut whole = Transcription::new(&m, &lang, 4).unwrap();
        if a[2] == "names" { whole.set_context_phrases(&NAMES, 0.0); }
        whole.push(&x);
        whole.finish();
        let said: String = whole.by_ref().map(|w| text(&w)).collect();
        let took = t.elapsed().as_millis();
        // Live: how much work it is while somebody speaks, and how long the end takes.
        let (mut live, mut work, mut end) = (String::new(), 0, 0);
        if a[2] == "live" {
            let mut s = Session::new(&m, &lang, Options { low_cpu: true, ..Options::default() }).unwrap();
            let t = Instant::now();
            let mut all = Vec::new();
            for bit in x.chunks(1600) { all.extend(s.push(bit)); }
            work = t.elapsed().as_millis();
            let t = Instant::now();
            all.extend(s.finish());
            end = t.elapsed().as_millis();
            for e in all { if let Event::Commit(w) = e { live += &text(&w); } }
        }
        println!("{file}\t{took}\t{}\t{work}\t{end}\t{}", said.trim(), live.trim());
    }
}
