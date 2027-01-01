//! What he thinks with. He can switch between his brains at any time, and
//! what he remembers belongs to him and not to any of them.
//!
//! Claude Code with a plan of your own (claude.rs), Gemini with a free key of
//! your own (gemini.rs, the page calls it "free"), and the ones in others.rs: a
//! small one on this PC, and any other one you have the address of.

use crate::others::{self, Kind};
use crate::pc::{folder, open, write_whole};
use crate::reach::{self, Access};
use crate::{claude, gemini};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::fs;
use std::io::Write;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

const PERSONA: &str = include_str!("persona.md");
/// Who he is in few words, for a brain that reads slowly.
const SMALL: &str = include_str!("small.md");
const DREAM: &str = include_str!("dream.md");
const STUDY: &str = include_str!("study.md");
/// Past exchanges he is reminded of when he wakes up.
const RECALL: usize = 14;
/// Facts in his memory before he starts tidying it.
const TIDY_FROM: usize = 25;

pub fn call(name: &str, args: &Value) -> Result<Value, String> {
    let text = |name: &str| args[name].as_str().unwrap_or_default();
    let extras = || args["extras"].as_array().cloned().unwrap_or_default();
    let (free, other) = (text("model") == "free", Kind::of(text("model")));
    let nothing = |r: Result<(), String>| r.map(|()| Value::Null);
    Ok(match name {
        "mind_brains" => json!({
            "claude": claude::find().is_some(), "free": gemini::key().is_some(), "own": Kind::Own.ready(), "local": Kind::Local.ready()
        }),
        "mind_status" if other.is_some() => json!(if other.is_some_and(Kind::ready) { "ready" } else { "missing" }),
        "mind_status" if free => json!(if gemini::key().is_some() { "ready" } else { "missing" }),
        "mind_status" => json!(claude::status()),
        // Without a way out there is no need to wait for an answer that can't come.
        "mind_send" if other != Some(Kind::Local) && Kind::Local.ready() && !others::online() => return Err("offline".into()),
        "mind_send" if other.is_some() => {
            json!(others::send(other.ok_or("missing")?, text("text"), &extras(), Access::from(text("access")))?)
        }
        "mind_send" if free => json!(gemini::send(text("text"), &extras(), Access::from(text("access")))?),
        "mind_send" => json!(claude::send(text("text"), extras(), text("model"), text("access"))?),
        "mind_online" => json!(others::online()),
        "mind_wake" if free => Value::Null,
        "mind_wake" if other.is_some() => {
            others::wake(other.ok_or("missing")?);
            Value::Null
        }
        "mind_wake" => return nothing(claude::wake(text("model"), text("access"))),
        "mind_stop" => {
            reach::stop();
            others::hush();
            gemini::hush();
            claude::hush();
            Value::Null
        }
        "mind_reset" => {
            reach::stop();
            others::reset();
            gemini::reset();
            claude::reset();
            Value::Null
        }
        "mind_permit" => {
            let (id, allow) = (args["id"].as_u64().unwrap_or(0), args["allow"].as_bool().unwrap_or(false));
            if !reach::permit(id, allow) {
                claude::permit(id, allow);
            }
            Value::Null
        }
        "mind_sign_in" => return nothing(claude::sign_in()),
        "mind_install" => json!(claude::install()),
        "mind_keep" => return nothing(keep(args)),
        "mind_past" => past(),
        "mind_open_log" => json!(reach::diary().is_file() && open(&reach::diary().display().to_string())),
        "mind_open_memory" => return nothing(open_memory()),
        "free_page" => json!(open("https://aistudio.google.com/apikey")),
        "free_key" => return nothing(gemini::take(text("key"))),
        "free_forget" => {
            gemini::forget();
            Value::Null
        }
        "free_left" => Value::Null,
        "other_take" => return nothing(others::take(args)),
        "other_forget" => {
            others::forget();
            Value::Null
        }
        "local_state" => others::state(),
        "local_get" => return nothing(others::get(text("which"))),
        "local_use" => return nothing(others::choose(text("which"))),
        "local_drop" => {
            others::drop_one(text("which"));
            Value::Null
        }
        "trip_start" => json!(claude::trip(text("question"), text("model"), args["capped"] != false)?),
        "trip_stop" => {
            claude::no_trip();
            Value::Null
        }
        "dream" => json!(dream(text("notes"), args["chats"].as_u64().unwrap_or(1), text("model"))?),
        "study_make" => json!(think("study.md", STUDY, text("text"), extras(), text("model"), true, Duration::from_secs(240))?),
        "translate" => {
            json!(think("translate.md", text("system"), text("text"), Vec::new(), text("model"), false, Duration::from_secs(60))?)
        }
        "think" => {
            let (system, clever) = (text("system"), args["clever"].as_bool().unwrap_or(false));
            json!(think("think.md", system, text("text"), extras(), text("model"), clever, Duration::from_secs(120))?)
        }
        "memory_add" => {
            learn(args, 5)?;
            Value::Null
        }
        "memory_tidy" => json!(tidy(&args["facts"]).is_some()),
        _ => return Err(format!("{name}: unknown")),
    })
}

/// Answers of all brains are told apart by a number.
pub fn number() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// Passes on a piece of an answer.
pub fn tell(run: u64, kind: &str, text: &str) {
    crate::tell_later("mind", json!({ "run": run, "kind": kind, "text": text }));
}

/// One quiet thought, with no tools and no conversation around it.
fn think(name: &str, system: &str, text: &str, extras: Vec<Value>, model: &str, clever: bool, most: Duration) -> Result<String, String> {
    match Kind::of(model) {
        Some(kind) => others::think(kind, system, text, &extras, most),
        None if model == "free" => gemini::think(system, text, &extras, clever, most),
        None => claude::think(name, system, text, extras, model, most),
    }
}

/// Who he is for the small brain on this PC, with a little of what he knows.
pub fn small() -> String {
    let (memory, chat) = (known(&memory(), 900), chats(3, 160));
    let mut p = SMALL.to_string();
    if !memory.trim().is_empty() {
        p += &format!("\nWhat you remember about them:\n{memory}\n");
    }
    if !chat.is_empty() {
        p += &format!("\nWhat you two said last:\n{chat}");
    }
    p
}

pub fn clip(s: &str, max: usize) -> &str {
    s.char_indices().nth(max).map_or(s, |(i, _)| &s[..i])
}

// ---- What he knows -----------------------------------------------------------

fn memory() -> String {
    fs::read_to_string(folder().join("memory.md")).unwrap_or_default()
}

/// The last things that were said.
fn chats(most: usize, long: usize) -> String {
    let text = fs::read_to_string(folder().join("chat.jsonl")).unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    let told = |line: &&str| {
        let v: Value = serde_json::from_str(line).ok()?;
        let part = |k: &str| clip(v[k].as_str().unwrap_or(""), long).to_string();
        Some(format!("[{}]\nthem: {}\nyou: {}\n", part("at"), part("you"), part("him")))
    };
    lines[lines.len().saturating_sub(most)..].iter().filter_map(told).collect()
}

/// Everything he knows. `body` says what he can do on this PC with this brain.
pub fn prompt(body: &str) -> String {
    let mut p = format!("{PERSONA}{body}");
    let memory = memory();
    if !memory.trim().is_empty() {
        p += &format!("\n# What you remember about them\n{}\n", known(&memory, 9000));
    }
    let chat = chats(RECALL, 600);
    if !chat.is_empty() {
        p += &format!("\n# Your last few conversations\n{chat}");
    }
    p
}

/// Writes down a finished exchange, and what he wants to remember.
fn keep(args: &Value) -> Result<(), String> {
    let text = |name: &str| args[name].as_str().unwrap_or_default();
    let home = folder();
    fs::create_dir_all(&home).map_err(|e| e.to_string())?;
    let add = |name: &str, text: String| {
        let file = fs::OpenOptions::new().create(true).append(true).open(home.join(name));
        file.and_then(|mut f| f.write_all(text.as_bytes())).map_err(|e| e.to_string())
    };
    add("chat.jsonl", json!({ "at": text("at"), "you": text("you"), "him": text("him") }).to_string() + "\n")?;
    for old in args["gone"].as_array().into_iter().flatten().filter_map(Value::as_str).take(3) {
        if let Some(rest) = without(&memory(), old) {
            write_whole(&home.join("memory.md"), rest.as_bytes())?;
        }
    }
    learn(args, 3)
}

/// Adds what he does not know yet.
fn learn(args: &Value, most: usize) -> Result<(), String> {
    let day = args["day"].as_str().unwrap_or_default();
    let mut all = memory();
    let before = all.len();
    for fact in args["facts"].as_array().into_iter().flatten().filter_map(Value::as_str).take(most) {
        let fact = clip(fact.trim(), 240).replace(['\n', '\r'], " ");
        if !fact.is_empty() && !facts(&all).iter().any(|l| alike(l, &fact) > 0.84) {
            if !all.is_empty() && !all.ends_with('\n') {
                all.push('\n');
            }
            all += &format!("- {fact} ({day})\n");
        }
    }
    if all.len() == before { Ok(()) } else { write_whole(&folder().join("memory.md"), all.as_bytes()) }
}

/// The words of a note, without its date and the ones that are in every note.
fn words(note: &str) -> HashSet<String> {
    let small = ["they", "their", "them", "the", "a", "an", "is", "are", "to", "of", "and", "in", "on", "s"];
    let note = note.trim();
    let note =
        note.rsplit_once(" (").filter(|(_, d)| d.ends_with(')') && d.starts_with(|c: char| c.is_ascii_digit())).map_or(note, |n| n.0);
    let all = note.split(|c: char| !c.is_alphanumeric()).map(str::to_lowercase);
    all.filter(|w| !w.is_empty() && !small.contains(&w.as_str())).collect()
}

/// How much two notes say the same, from 0 to 1.
fn alike(a: &str, b: &str) -> f32 {
    let (a, b) = (words(a), words(b));
    let all = a.union(&b).count();
    if all == 0 { 0.0 } else { a.intersection(&b).count() as f32 / all as f32 }
}

/// His memory without the one note that is meant. None if it is not clear which.
fn without(memory: &str, old: &str) -> Option<String> {
    let lines: Vec<&str> = memory.lines().collect();
    let (i, much) = lines.iter().map(|l| alike(l, old)).enumerate().max_by(|a, b| a.1.total_cmp(&b.1))?;
    (much >= 0.5).then(|| lines.iter().enumerate().filter(|l| l.0 != i).flat_map(|l| [l.1, "\n"]).collect())
}

/// What fits of it: who they are, which he learned first, and everything newer.
fn known(memory: &str, most: usize) -> String {
    if memory.len() <= most {
        return memory.to_string();
    }
    let all = facts(memory);
    let (mut first, mut left) = (0, most);
    while first < 15 && first < all.len() && all[first].len() < left {
        left -= all[first].len() + 1;
        first += 1;
    }
    let mut from = all.len();
    while from > first && all[from - 1].len() < left {
        from -= 1;
        left -= all[from].len() + 1;
    }
    [&all[..first], &all[from..]].concat().join("\n")
}

/// How much there was to talk about so far, and since which day.
fn past() -> Value {
    let log = fs::read_to_string(folder().join("chat.jsonl")).unwrap_or_default();
    let first = log.lines().next().and_then(|l| serde_json::from_str::<Value>(l).ok()).unwrap_or_default();
    json!({ "chats": log.lines().count(), "since": clip(first["at"].as_str().unwrap_or(""), 10) })
}

/// His notes are plain text: anything in them can be read, changed or deleted.
fn open_memory() -> Result<(), String> {
    let path = folder().join("memory.md");
    if !path.exists() {
        write_whole(&path, b"")?;
    }
    open(&path.display().to_string()).then_some(()).ok_or_else(|| "nothing opens it".into())
}

// ---- Dreams ------------------------------------------------------------------

/// What his memory said when he fell asleep, so he never overwrites something that was changed since.
static ASLEEP: Mutex<Option<String>> = Mutex::new(None);

fn facts(memory: &str) -> Vec<&str> {
    memory.lines().map(str::trim).filter(|l| !l.is_empty()).collect()
}

/// The page checks what comes back before it uses it.
fn dream(notes: &str, last: u64, model: &str) -> Result<String, String> {
    let (memory, talk) = (memory(), chats(last.clamp(1, 40) as usize, 500));
    // Only what he can see whole can be tidied.
    let tidy = facts(&memory).len() >= TIDY_FROM && memory.len() < 12_000;
    let text = format!(
        "{notes}\n\nWhat you two said lately:\n{}\nWhat you remember about them:\n{}\n\n{}",
        if talk.is_empty() { "nothing\n" } else { &talk },
        known(&memory, 12_000),
        if tidy { "Please tidy the memory list this time." } else { "Leave the memory list empty this time." }
    );
    if let Ok(mut asleep) = ASLEEP.lock() {
        *asleep = tidy.then_some(memory);
    }
    think("dream.md", &format!("{PERSONA}\n{DREAM}"), &text, Vec::new(), model, false, Duration::from_secs(150))
}

/// Is a tidied list safe to use in place of the old one?
fn tidied(old: &str, new: &[String]) -> Option<String> {
    let before = facts(old).len();
    let clean = |f: &String| clip(&f.trim().replace(['\n', '\r'], " "), 260).to_string();
    let new: Vec<String> = new.iter().map(clean).filter(|f| !f.is_empty()).collect();
    // Losing more than half would be forgetting, not tidying.
    let fine = before >= TIDY_FROM && new.len() * 2 >= before && new.len() <= before;
    fine.then(|| new.iter().flat_map(|f| ["- ", f.trim_start_matches("- "), "\n"]).collect())
}

/// Swaps in the tidied memory, and keeps the old one next to it.
fn tidy(facts: &Value) -> Option<()> {
    let old = ASLEEP.lock().ok()?.take()?;
    let new: Vec<String> = facts.as_array()?.iter().filter_map(|f| f.as_str().map(String::from)).collect();
    let new = tidied(&old, &new).filter(|_| memory() == old)?;
    write_whole(&folder().join("memory-before-tidying.md"), old.as_bytes()).ok()?;
    write_whole(&folder().join("memory.md"), new.as_bytes()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tidying_never_forgets_too_much() {
        let old: String = (0..30).flat_map(|i| ["- fact ".to_string(), i.to_string(), "\n".into()]).collect();
        let some = |n: usize| (0..n).map(|i| format!("- fact {i}")).collect::<Vec<_>>();
        assert!(tidied(&old, &some(24)).unwrap().starts_with("- fact 0\n- fact 1\n"));
        assert!([9, 31].iter().all(|n| tidied(&old, &some(*n)).is_none()));
        assert!(tidied("- one\n", &some(1)).is_none());
    }

    #[test]
    fn knows_which_note_is_meant() {
        let all = "- they study physics in lahore (2026-12-01)\n- their cousin ali plays guitar (2026-12-02)\n";
        assert_eq!(without(all, "they study physics").as_deref(), Some("- their cousin ali plays guitar (2026-12-02)\n"));
        assert!(without(all, "they like tea").is_none() && without("", "x").is_none());
        assert!(alike("- their cousin ali plays guitar (2026-12-02)", "cousin Ali plays guitar") > 0.84);
        assert!(alike("- they like green tea (2026-12-02)", "they like black coffee") < 0.5);
    }

    #[test]
    fn keeps_the_first_and_the_newest_in_mind() {
        let all: String = (0..900).flat_map(|i| ["- a small fact with the number ".to_string(), i.to_string(), "\n".into()]).collect();
        let k = known(&all, 9000);
        assert!(k.len() <= 9000 && k.contains("number 0\n") && k.ends_with("number 899") && !k.contains("number 300\n"));
        assert_eq!(known("- one\n", 9000), "- one\n");
    }

    #[test]
    fn cuts_between_letters() {
        assert_eq!((clip("grün", 3), clip("abc", 9)), ("grü", "abc"));
    }
}
