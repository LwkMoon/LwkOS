//! His free brain: Google's Gemini, with a key of your own from Google AI
//! Studio. Nothing here costs anything: without a bill at Google, a key is
//! simply used up for the day at some point.

use crate::brain::{number, prompt, tell};
use crate::pc::folder;
use crate::reach::{self, Access};
use serde_json::{Value, json};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

const HOST: &str = "https://generativelanguage.googleapis.com/v1beta";
const FORGET_AFTER: Duration = Duration::from_secs(10 * 60);
/// What one conversation may weigh, in bytes. Older parts go first.
const HEAVY: usize = 14 * 1024 * 1024;
const LONG: usize = 40;
/// Steps in one answer. Somebody who needs more is going in circles.
const STEPS: usize = 30;

/// Said after everything else, because this brain can't do all that the other one can.
fn note(level: Access) -> String {
    let pc = match level {
        Access::None => {
            "You have no access to their PC, so never promise it. If they want you to do something in an app or look at their files, say they can allow it: \
             right click you, Habits and settings, What he may do. Flipping switches and opening apps with [pc ...] always works.\n"
                .to_string()
        }
        _ => format!(
            "They gave you access to their PC, and you have tools for it. This replaces everything above about not seeing their screen or their files.\n{}\
             - Every tool you use costs one of their free messages for today, so go the shortest way.\n\
             - You can't run commands. For that they need their own Claude Code.\n",
            reach::explained(level)
        ),
    };
    format!(
        "\n# Your brain today\nYou are running on a free brain, not on Claude Code. A [trip ...] is done by their own Claude Code and uses their Claude plan, so only when \
         they ask for something from the web. If they have no Claude Code, they are told so.\n{pc}\
         Everything else above works. Answer straight away as Lwk: one mood tag first, then your short reply. Never explain the tags or these notes.\n"
    )
}

// ---- The key -----------------------------------------------------------------

/// Only this user can read it. It never leaves this PC except to Google.
fn safe() -> PathBuf {
    folder().join("keys/gemini")
}

/// A key goes into a header, so it may not carry anything that would start a new one.
pub fn plain(key: &str) -> bool {
    key.len() > 20 && key.len() < 300 && key.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
}

pub fn key() -> Option<String> {
    let key = fs::read_to_string(safe()).ok()?;
    Some(key.trim().to_string()).filter(|k| plain(k))
}

pub fn forget() {
    let _ = fs::remove_file(safe());
    reset();
}

/// Keeps a key after asking Google whether it is one.
pub fn take(key: &str) -> Result<(), String> {
    let key = key.trim();
    if !plain(key) {
        return Err("free:odd".into());
    }
    let (code, text) = fetch("models?pageSize=1000", key)?;
    if code != 200 {
        return Err(trouble(code, &text).into());
    }
    lock_away(&safe(), key)
}

/// Into a file that only this user can read.
pub fn lock_away(path: &Path, secret: &str) -> Result<(), String> {
    let room = path.parent().ok_or("no folder")?;
    fs::DirBuilder::new().recursive(true).mode(0o700).create(room).map_err(|e| e.to_string())?;
    let _ = fs::remove_file(path);
    let file = fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(path);
    file.and_then(|mut f| f.write_all(secret.as_bytes())).map_err(|e| e.to_string())
}

// ---- Talking to them -----------------------------------------------------------

/// The key goes in through a pipe, never on the command line, where other programs could read it.
fn curl(what: &str, key: &str, body: Option<&Letter>, most: u64) -> Result<Child, String> {
    let mut c = Command::new("curl");
    c.args(["-q", "-sS", "-N", "--proto", "=https", "--connect-timeout", "20", "--max-time", &most.to_string()]);
    c.args(["-w", "\n%{http_code}", "-H", "@-", "-H", "Content-Type: application/json"]);
    if let Some(letter) = body {
        // "Expect" would only add a round trip before anything is sent.
        c.args(["-H", "Expect:", "--data-binary"]).arg(format!("@{}", letter.0.display()));
    }
    let child = c.arg(format!("{HOST}/{what}")).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
    let mut child = child.map_err(|e| e.to_string())?;
    let _ = child.stdin.take().ok_or("no stdin")?.write_all(format!("x-goog-api-key: {key}\n").as_bytes());
    Ok(child)
}

/// Something small with a whole answer: the status, then the text.
fn fetch(what: &str, key: &str) -> Result<(u16, String), String> {
    let mut child = curl(what, key, None, 30)?;
    let mut all = String::new();
    child.stdout.take().ok_or("no stdout")?.take(24 << 20).read_to_string(&mut all).map_err(|e| e.to_string())?;
    let _ = child.wait();
    let (text, code) = all.rsplit_once('\n').unwrap_or(("", &all));
    match code.trim().parse() {
        Ok(0) | Err(_) => Err("offline".into()),
        Ok(n) => Ok((n, text.to_string())),
    }
}

/// What he is about to send, in a file only for as long as sending takes.
pub struct Letter(pub PathBuf);

impl Letter {
    pub fn write(body: &Value) -> Result<Self, String> {
        let letter = Self(folder().join("mind").join(format!("letter-{}-{}.json", std::process::id(), number())));
        crate::pc::write_whole(&letter.0, body.to_string().as_bytes())?;
        Ok(letter)
    }
}

impl Drop for Letter {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// What went wrong, in one word the page knows.
fn trouble(code: u16, words: &str) -> &'static str {
    let w = words.to_lowercase();
    match code {
        400 | 401 | 403 if w.contains("api key") || w.contains("api_key") || w.contains("authentication") => "free:out",
        400 | 403 if w.contains("location") => "free:place",
        429 if w.contains("perday") || w.contains("per day") || w.contains("daily") => "free:used",
        413 => "free:heavy",
        400 if w.contains("token count") || w.contains("too large") || w.contains("payload") => "free:heavy",
        400 | 403 => "free:empty",
        _ => "free:busy",
    }
}

/// Puts an answer together while it streams in.
#[derive(Default)]
struct Answer {
    text: String,
    /// Everything as it came. Some parts carry a seal that has to go back with them.
    parts: Vec<Value>,
    rest: String,
    code: u16,
    /// Google did not want to answer this.
    refused: bool,
}

impl Answer {
    /// Reads one line, and gives what is new in it.
    fn line(&mut self, line: &str) -> Option<String> {
        let line = line.trim();
        if let Some(data) = line.strip_prefix("data:") {
            let v: Value = serde_json::from_str(data.trim()).ok()?;
            let one = &v["candidates"][0];
            self.refused |= v["promptFeedback"]["blockReason"].is_string()
                || matches!(one["finishReason"].as_str(), Some("SAFETY" | "PROHIBITED_CONTENT" | "BLOCKLIST" | "RECITATION"));
            let parts = one["content"]["parts"].as_array()?;
            let more: String = parts.iter().filter(|p| p["thought"] != true).filter_map(|p| p["text"].as_str()).collect();
            self.parts.extend(parts.iter().filter(|p| p["thought"] != true).cloned());
            self.text += &more;
            return Some(more).filter(|m| !m.is_empty());
        }
        if line.len() == 3 && line.bytes().all(|b| b.is_ascii_digit()) {
            self.code = line.parse().unwrap_or(0);
        } else if self.rest.len() < 20_000 {
            self.rest += line;
        }
        None
    }

    /// What he wants to do before he goes on.
    fn calls(&self) -> Vec<Value> {
        self.parts.iter().filter(|p| p["functionCall"]["name"].is_string()).map(|p| p["functionCall"].clone()).collect()
    }

    fn end(self) -> Result<Self, String> {
        match self.code {
            0 => Err(if self.text.is_empty() { "offline" } else { "free:busy" }.into()),
            200 if self.text.trim().is_empty() && self.calls().is_empty() => {
                Err(if self.refused { "free:refused" } else { "free:empty" }.into())
            }
            200 => Ok(self),
            c => Err(trouble(c, &self.rest).into()),
        }
    }
}

// ---- Which one -----------------------------------------------------------------

/// The ones for talking, the best first: the newest quick one, then the newest small one, and
/// then the ones before. Each has free messages of its own.
fn pick(text: &str) -> Vec<String> {
    let v: Value = serde_json::from_str(text).unwrap_or_default();
    let mut found: Vec<(u32, bool, String)> = Vec::new();
    for m in v["models"].as_array().into_iter().flatten() {
        let Some(name) = m["name"].as_str().and_then(|n| n.strip_prefix("models/")) else { continue };
        let talks = m["supportedGenerationMethods"].as_array().is_some_and(|a| a.iter().any(|x| x == "generateContent"));
        // gemini-3.8-flash, but not gemini-3.8-flash-image or a preview.
        let Some((version, kind)) = name.strip_prefix("gemini-").and_then(|n| n.split_once("-flash")) else { continue };
        let Some(version) = version.parse::<f32>().ok().filter(|_| talks && matches!(kind, "" | "-lite")) else { continue };
        found.push(((version * 10.0).round() as u32, kind.is_empty(), name.into()));
    }
    found.sort_by(|a, b| b.cmp(a));
    let of = |big: bool| found.iter().filter(move |f| f.1 == big).map(|f| f.2.clone());
    let (big, small): (Vec<_>, Vec<_>) = (of(true).take(2).collect(), of(false).take(2).collect());
    let mut out = Vec::new();
    for i in 0..2 {
        out.extend(big.get(i).cloned());
        out.extend(small.get(i).cloned());
    }
    out
}

fn models(key: &str) -> Vec<String> {
    static KNOWN: Mutex<Option<(Instant, Vec<String>)>> = Mutex::new(None);
    if let Some((at, models)) = KNOWN.lock().unwrap_or_else(PoisonError::into_inner).as_ref() {
        if at.elapsed() < Duration::from_secs(6 * 3600) {
            return models.clone();
        }
    }
    let found = fetch("models?pageSize=1000", key).ok().filter(|r| r.0 == 200).map(|r| pick(&r.1)).unwrap_or_default();
    if found.is_empty() {
        // Always the newest one, by the name Google promises to keep.
        return vec!["gemini-flash-latest".into()];
    }
    *KNOWN.lock().unwrap_or_else(PoisonError::into_inner) = Some((Instant::now(), found.clone()));
    found
}

// ---- One question ----------------------------------------------------------------

/// Pictures and files the way they want them.
fn part(block: &Value) -> Value {
    let s = &block["source"];
    match block["type"].as_str() {
        Some("image" | "document") => json!({ "inlineData": { "mimeType": s["media_type"], "data": s["data"] } }),
        _ => json!({ "text": block["text"].as_str().unwrap_or("") }),
    }
}

fn said(role: &str, extras: &[Value], text: &str) -> Value {
    let mut parts: Vec<Value> = extras.iter().map(part).collect();
    parts.push(json!({ "text": text }));
    json!({ "role": role, "parts": parts })
}

struct Question {
    system: String,
    past: Vec<Value>,
    clever: bool,
    most: Duration,
    /// What he may use, if anything.
    tools: Vec<Value>,
    /// Who answered last. One answer comes from one of them.
    who: Option<String>,
}

impl Question {
    fn body(&self, model: &str) -> Value {
        let mut settings = json!({ "maxOutputTokens": if self.clever { 16_000 } else { 4_000 } });
        // Left alone, it thinks for a long time before the first word. The old ones do not know this.
        if !model.starts_with("gemini-2") {
            settings["thinkingConfig"] = json!({ "thinkingLevel": if self.clever { "MEDIUM" } else { "LOW" } });
        }
        let mut body =
            json!({ "systemInstruction": { "parts": [{ "text": self.system }] }, "contents": self.past, "generationConfig": settings });
        if !self.tools.is_empty() {
            body["tools"] = json!([{ "functionDeclarations": self.tools }]);
        }
        body
    }

    /// Asks one after the other until somebody answers. `held` lets someone else stop it halfway.
    fn ask(
        &mut self,
        key: &str,
        held: &Mutex<Option<Child>>,
        going: impl Fn() -> bool,
        mut tell: impl FnMut(&str),
    ) -> Result<Answer, String> {
        let mut worst = String::new();
        for model in self.who.clone().map_or_else(|| models(key), |w| vec![w.clone(), w]) {
            let letter = Letter::write(&self.body(&model))?;
            let mut child = curl(&format!("models/{model}:streamGenerateContent?alt=sse"), key, Some(&letter), self.most.as_secs())?;
            let out = child.stdout.take().ok_or("no stdout")?;
            *hold(held) = Some(child);
            if !going() {
                stop(held);
                return Err("stopped".into());
            }
            let mut answer = Answer::default();
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                if let Some(more) = answer.line(&line) {
                    tell(&more);
                }
            }
            if let Some(mut child) = hold(held).take() {
                let _ = child.wait();
            }
            let silent = answer.text.is_empty();
            let e = match answer.end() {
                Ok(answer) => {
                    self.who = Some(model);
                    return Ok(answer);
                }
                Err(e) => e,
            };
            if self.who.is_some() {
                // In the middle of something, the same one is asked again after a moment.
                thread::sleep(Duration::from_secs(4));
            }
            // Somebody else may still have time. The rest is the same for all of them.
            if !silent || !going() || !matches!(e.as_str(), "free:busy" | "free:used" | "free:empty") {
                return Err(e);
            }
            eprintln!("lwkbuddy: {model}: {e}");
            // Only used up for today when all of them are.
            worst = if worst.is_empty() || worst == e { e } else { "free:busy".into() };
        }
        Err(worst)
    }
}

pub fn hold(held: &Mutex<Option<Child>>) -> MutexGuard<'_, Option<Child>> {
    held.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn stop(held: &Mutex<Option<Child>>) {
    if let Some(mut child) = hold(held).take() {
        let _ = child.kill();
        let _ = child.wait();
    }
}

// ---- Chatting --------------------------------------------------------------------

struct Chat {
    /// Which message he is answering.
    turn: u64,
    system: String,
    past: Vec<Value>,
    used: Option<Instant>,
}

static CHAT: Mutex<Chat> = Mutex::new(Chat { turn: 0, system: String::new(), past: Vec::new(), used: None });
static HELD: Mutex<Option<Child>> = Mutex::new(None);

fn chat() -> MutexGuard<'static, Chat> {
    CHAT.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Lets go of the oldest parts, but never of what was said last. It has to begin with a question.
fn lighten(past: &mut Vec<Value>) {
    let weight = |v: &Value| v.to_string().len();
    let mut total: usize = past.iter().map(weight).sum();
    while past.len() > 1 && (total > HEAVY || past.len() > LONG || past[0]["role"] == "model") {
        total -= weight(&past.remove(0));
    }
}

/// Starts an answer and gives its number. It arrives the same way as from his other brain.
pub fn send(text: &str, extras: &[Value], level: Access) -> Result<u64, String> {
    let key = key().ok_or("missing")?;
    hush();
    let (turn, mut question) = {
        let mut chat = chat();
        if chat.past.is_empty() || chat.used.is_some_and(|t| t.elapsed() > FORGET_AFTER) {
            chat.past.clear();
            chat.system = prompt(&note(level));
        }
        chat.used = Some(Instant::now());
        chat.past.push(said("user", extras, text));
        lighten(&mut chat.past);
        chat.turn = number();
        let (system, past) = (chat.system.clone(), chat.past.clone());
        (chat.turn, Question { system, past, clever: false, most: Duration::from_secs(75), tools: declared(level), who: None })
    };
    reach::begin(turn, level);
    thread::spawn(move || {
        let mine = || chat().turn == turn;
        let result = work(&mut question, &key, turn, mine);
        reach::end(turn);
        let mut chat = chat();
        if chat.turn != turn {
            return;
        }
        chat.used = Some(Instant::now());
        match &result {
            Ok(text) => chat.past.push(said("model", &[], text)),
            Err(_) => drop(chat.past.pop()),
        }
        drop(chat);
        match result {
            Ok(text) => tell(turn, "done", &text),
            Err(e) => tell(turn, "error", &e),
        }
    });
    Ok(turn)
}

/// The hands, the way Google wants to hear about them.
pub fn declared(level: Access) -> Vec<Value> {
    let one = |t: Value| {
        let mut d = json!({ "name": t["name"], "description": t["description"] });
        // Something that takes nothing may not say that it takes an empty thing.
        if t["takes"]["properties"].as_object().is_some_and(|p| !p.is_empty()) {
            d["parameters"] = t["takes"].clone();
        }
        d
    };
    reach::offered(level, true).into_iter().map(one).collect()
}

/// Answers, and uses his hands in between for as long as it takes.
fn work(question: &mut Question, key: &str, turn: u64, mine: impl Fn() -> bool + Copy) -> Result<String, String> {
    for _ in 0..STEPS {
        let answer = question.ask(key, &HELD, mine, |more| {
            if mine() {
                tell(turn, "delta", more);
            }
        })?;
        let calls = answer.calls();
        if calls.is_empty() {
            return Ok(answer.text);
        }
        question.past.push(json!({ "role": "model", "parts": answer.parts }));
        let mut told = Vec::new();
        for call in calls {
            if !mine() {
                return Err("stopped".into());
            }
            let (name, args) = (call["name"].as_str().unwrap_or(""), reach::plain(&call["args"]));
            tell(turn, "step", &reach::step(name, &args));
            told.extend(result(&call, reach::act(name, &args, true), question.who.as_deref().unwrap_or("")));
        }
        forget_pictures(&mut question.past);
        question.past.push(json!({ "role": "user", "parts": told }));
    }
    Ok("[mood worried] i went in circles there, so i stopped. tell me what to look at?".into())
}

/// What came of it, with the picture if there is one.
fn result(call: &Value, came: Result<Vec<Value>, String>, model: &str) -> Vec<Value> {
    let (mut text, mut pictures) = (String::new(), Vec::new());
    let failed = came.is_err();
    for block in came.unwrap_or_else(|e| vec![json!({ "type": "text", "text": e })]) {
        match block["type"].as_str() {
            Some("image") => pictures.push(json!({ "inlineData": { "mimeType": block["mimeType"], "data": block["data"] } })),
            _ => text += block["text"].as_str().unwrap_or(""),
        }
    }
    let mut r = json!({ "name": call["name"], "response": if failed { json!({ "error": text }) } else { json!({ "result": text }) } });
    if call["id"].is_string() {
        r["id"] = call["id"].clone();
    }
    // The newer ones take a picture as a part of the answer, the older ones only beside it.
    if !pictures.is_empty() && !model.starts_with("gemini-2") {
        r["parts"] = json!(std::mem::take(&mut pictures));
    }
    let mut all = vec![json!({ "functionResponse": r })];
    all.extend(pictures);
    all
}

/// Only the newest picture of the screen is worth sending again and again.
fn forget_pictures(past: &mut [Value]) {
    for part in past.iter_mut().filter_map(|m| m["parts"].as_array_mut()).flatten() {
        if let Some(r) = part.get_mut("functionResponse").and_then(Value::as_object_mut) {
            if r.remove("parts").is_some() {
                r.insert("response".into(), json!({ "result": "(an older picture of the screen)" }));
            }
        }
    }
}

/// Stops the answer. What was said last goes too, or he would answer it next time.
pub fn hush() {
    {
        let mut chat = chat();
        chat.turn = 0;
        if chat.past.last().is_some_and(|m| m["role"] == "user") {
            chat.past.pop();
        }
    }
    stop(&HELD);
}

pub fn reset() {
    hush();
    chat().past.clear();
}

pub fn think(system: &str, text: &str, extras: &[Value], clever: bool, most: Duration) -> Result<String, String> {
    let key = key().ok_or("missing")?;
    let past = vec![said("user", extras, text)];
    let mut question = Question { system: system.into(), past, clever, most, tools: Vec::new(), who: None };
    question.ask(&key, &Mutex::new(None), || true, |_| {}).map(|a| a.text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_only_a_key() {
        assert!(plain("AIzaSyA-not_a_real_key_0123456789abc"));
        assert!(["", "short", "a key with spaces in it, long enough", "AIzaSyA-not_a_real_key\nX-Evil: 1"].iter().all(|k| !plain(k)));
    }

    #[test]
    fn picks_the_newest_for_talking() {
        let model = |name: &str| json!({ "name": format!("models/{name}"), "supportedGenerationMethods": ["generateContent"] });
        let names = [
            "gemini-3.6-flash",
            "gemini-3.8-flash",
            "gemini-3.5-flash-lite",
            "gemini-3.8-flash-image",
            "gemini-flash-latest",
            "gemini-3.1-flash-lite",
            "gemini-4-carbon",
            "gemini-3.9-flash-preview",
            "gemini-2.5-flash",
            "gemma-4",
        ];
        let list = json!({ "models": names.map(model) }).to_string();
        assert_eq!(pick(&list), ["gemini-3.8-flash", "gemini-3.5-flash-lite", "gemini-3.6-flash", "gemini-3.1-flash-lite"]);
        assert!(pick("nonsense").is_empty());
    }

    #[test]
    fn reads_an_answer_as_it_comes() {
        let mut a = Answer::default();
        assert_eq!(
            a.line(r#"data: {"candidates":[{"content":{"parts":[{"text":"hm","thought":true},{"text":"hel"}]}}]}"#),
            Some("hel".into())
        );
        assert_eq!(a.line(""), None);
        assert_eq!(a.line(r#"data: {"candidates":[{"content":{"parts":[{"text":"lo"}]},"finishReason":"STOP"}]}"#), Some("lo".into()));
        a.line("200");
        assert_eq!(a.end().map(|a| a.text), Ok("hello".into()));
        let mut a = Answer::default();
        a.line(r#"data: {"promptFeedback":{"blockReason":"SAFETY"}}"#);
        a.line("200");
        assert_eq!(a.end().map(|a| a.text), Err("free:refused".into()));
        assert_eq!(Answer::default().end().map(|a| a.text), Err("offline".into()));
    }

    #[test]
    fn hears_what_he_wants_to_do() {
        let mut a = Answer::default();
        a.line(r#"data: {"candidates":[{"content":{"parts":[{"functionCall":{"name":"press","args":{"number":3}},"thoughtSignature":"abc"}]}}]}"#);
        a.line("200");
        let a = a.end().unwrap_or_default();
        assert_eq!((a.calls()[0]["name"].as_str(), a.parts[0]["thoughtSignature"].as_str()), (Some("press"), Some("abc")));
        let picture = || {
            Ok(vec![json!({ "type": "image", "data": "AA", "mimeType": "image/jpeg" }), json!({ "type": "text", "text": "the screen" })])
        };
        let new = result(&a.calls()[0], picture(), "gemini-3.8-flash");
        assert_eq!((new.len(), &new[0]["functionResponse"]["parts"][0]["inlineData"]["data"]), (1, &json!("AA")));
        assert_eq!(result(&a.calls()[0], picture(), "gemini-2.5-flash").len(), 2);
        let mut past = vec![json!({ "role": "user", "parts": new })];
        forget_pictures(&mut past);
        assert!(!past[0].to_string().contains("AA") && past[0].to_string().contains("older picture"));
        assert_eq!(result(&a.calls()[0], Err("no".into()), "")[0]["functionResponse"]["response"]["error"], "no");
    }

    #[test]
    fn has_no_hands_without_access() {
        assert!(declared(Access::None).is_empty() && note(Access::None).contains("no access"));
        let all = declared(Access::Ask);
        let of = |name: &str| all.iter().find(|t| t["name"] == name).unwrap();
        assert!(of("windows").get("parameters").is_none() && of("press")["parameters"]["required"][0] == "number");
    }

    #[test]
    fn knows_what_went_wrong() {
        assert_eq!(trouble(400, r#"{"error":{"message":"API key not valid. Please pass a valid API key."}}"#), "free:out");
        assert_eq!(trouble(429, "GenerateRequestsPerDayPerProjectPerModel-FreeTier"), "free:used");
        assert_eq!((trouble(429, "per minute"), trouble(503, "")), ("free:busy", "free:busy"));
        assert_eq!(trouble(400, "User location is not supported for the API use."), "free:place");
    }

    #[test]
    fn forgets_the_oldest_first() {
        let mut past: Vec<Value> = (0..60).map(|i| said(if i % 2 == 0 { "user" } else { "model" }, &[], &i.to_string())).collect();
        past.push(said("user", &[], "last"));
        lighten(&mut past);
        assert!(past.len() <= LONG && past[0]["role"] == "user" && past[past.len() - 1]["parts"][0]["text"] == "last");
    }

    #[test]
    fn hands_over_pictures() {
        let block = json!({ "type": "image", "source": { "type": "base64", "media_type": "image/png", "data": "AA" } });
        assert_eq!(said("user", &[block], "what?")["parts"][0]["inlineData"]["mimeType"], "image/png");
    }
}
