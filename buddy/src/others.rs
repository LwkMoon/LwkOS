//! More brains, which all speak the same language: a small one that lives on this PC, and any
//! other you have the address of.
//!
//! The small one is for when there is no internet, or when nothing should leave this PC. It talks
//! through a socket only this user can open, and it sleeps when nobody asks it anything.

use crate::brain::{self, number, prompt, tell};
use crate::gemini::{Letter, hold, lock_away, plain, stop};
use crate::load::Thing;
use crate::pc::folder;
use crate::reach::{self, Access};
use serde_json::{Value, json};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

const PROGRAM: &str = "/usr/lib/lwkbuddy/small/llama-server";

/// The only shape his answers can have with the small brain.
const RULES: &str = include_str!("small.gbnf");
/// How he answers, for the small brain to follow. It learns more from these than from being told.
const SHOWN: [(&str, &str); 10] = [
    ("open firefox", "[mood happy] on it. [pc open firefox]"),
    ("how are you", "[mood smug] tiny, but fine. you?"),
    ("set the sound to 40 please", "[mood neutral] forty it is. [pc volume 40]"),
    ("where is my essay", "[mood neutral] let me look. [pc find essay]"),
    ("tell bilal on whatsapp i am on my way", "[mood happy] i'll write it. [write tell bilal on whatsapp i am on my way]"),
    ("why is the sky blue", "[mood proud] air scatters blue light more than red."),
    ("remind me in 10 minutes to drink water", "[mood smug] ten minutes. i will be annoying about it. [remind 10m | drink water]"),
    ("my dog is called rex", "[mood love] rex. good name. i'll keep that. [remember their dog is called rex]"),
    ("will it rain tomorrow", "[mood neutral] i can't see that without the internet."),
    ("i had a bad day", "[mood worried] that sounds heavy. want to tell me what happened?"),
];
const FORGET_AFTER: Duration = Duration::from_secs(10 * 60);
const STEPS: usize = 30;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Local,
    Own,
}

impl Kind {
    pub fn of(model: &str) -> Option<Self> {
        match model {
            "local" => Some(Self::Local),
            "own" => Some(Self::Own),
            _ => None,
        }
    }

    pub fn ready(self) -> bool {
        match self {
            Self::Local => settled().is_some(),
            Self::Own => own().is_some(),
        }
    }

    /// Only the one you chose yourself may use your PC. The small one is too small for it.
    fn hands(self, level: Access) -> Access {
        if self == Self::Own { level } else { Access::None }
    }

    fn system(self, level: Access) -> String {
        match self {
            Self::Local => brain::small(),
            Self::Own => prompt(&match level {
                Access::None => "\n# Your brain today\nYou have no access to their PC, so never promise it. Flipping switches and opening apps with [pc ...] \
                                 always works.\n"
                    .to_string(),
                _ => format!(
                    "\n# Your brain today\nThey gave you access to their PC, and you have tools for it. This replaces everything above about not seeing their \
                     screen or their files.\n{}- You can't run commands. For that they need their own Claude Code.\n",
                    reach::explained(level)
                ),
            }),
        }
    }
}

// ---- Keys and addresses --------------------------------------------------------

fn safe() -> PathBuf {
    folder().join("keys/own")
}

/// An address of your own. Without encryption only to this PC or one in the same house.
fn address(url: &str) -> Option<String> {
    let url = url.trim().trim_end_matches('/').trim_end_matches("/chat/completions");
    let fine = url.len() < 300 && url.bytes().all(|b| b.is_ascii_alphanumeric() || b"-._~:/%[]".contains(&b));
    let (kind, rest) = url.split_once("://")?;
    let host = rest.split('/').next()?;
    let bare = host.rsplit_once(':').filter(|(h, p)| !h.is_empty() && p.bytes().all(|b| b.is_ascii_digit())).map_or(host, |h| h.0);
    let near = matches!(bare, "localhost" | "[::1]")
        || bare.parse::<std::net::Ipv4Addr>().is_ok_and(|ip| ip.is_loopback() || ip.is_private())
        || bare.ends_with(".local");
    (fine && !bare.is_empty() && (kind == "https" || (kind == "http" && near))).then(|| url.to_string())
}

fn own() -> Option<(String, String, String)> {
    let v: Value = serde_json::from_str(&fs::read_to_string(safe()).ok()?).ok()?;
    let text = |k: &str| v[k].as_str().unwrap_or_default().to_string();
    Some((address(&text("url"))?, text("model"), text("key"))).filter(|o| !o.1.is_empty() && (o.2.is_empty() || plain(&o.2)))
}

/// Keeps an address after one small question to see whether it answers.
pub fn take(args: &Value) -> Result<(), String> {
    let text = |k: &str| args[k].as_str().unwrap_or_default().trim().to_string();
    let (key, url) = (text("key"), address(&text("url")).ok_or("other:address")?);
    if !key.is_empty() && !plain(&key) {
        return Err("other:odd".into());
    }
    let model = brain::clip(&text("name"), 120).to_string();
    if model.is_empty() {
        return Err("other:name".into());
    }
    let mut q = Question::new(Kind::Own, "Answer with one word.", vec![said("user", &[], "Say hi.")]);
    q.most = Duration::from_secs(60);
    q.ask(&Place { base: url.clone(), model: model.clone(), key: key.clone(), socket: None }, &Mutex::new(None), || true, |_| {})?;
    lock_away(&safe(), &json!({ "url": url, "model": model, "key": key }).to_string())
}

pub fn forget() {
    let _ = fs::remove_file(safe());
    reset();
}

// ---- The small one on this PC ----------------------------------------------------

struct Small {
    id: &'static str,
    name: &'static str,
    thing: Thing,
    /// How much memory the PC should have, in MB.
    needs: u64,
}

/// From small to big. All of them may be used and passed on freely (Apache 2.0).
const SMALL: [Small; 3] = [
    Small {
        id: "tiny",
        name: "Qwen3.5 0.8B",
        thing: Thing {
            url: "https://huggingface.co/unsloth/Qwen3.5-0.8B-GGUF/resolve/6ab461498e2023f6e3c1baea90a8f0fe38ab64d0/Qwen3.5-0.8B-Q4_K_M.gguf",
            size: 532_517_120,
            sha: "bd258782e35f7f458f8aced1adc053e6e92e89bc735ba3be89d38a06121dc517",
        },
        needs: 0,
    },
    Small {
        id: "small",
        name: "Qwen3.5 2B",
        thing: Thing {
            url: "https://huggingface.co/unsloth/Qwen3.5-2B-GGUF/resolve/f6d5376be1edb4d416d56da11e5397a961aca8ae/Qwen3.5-2B-Q4_K_M.gguf",
            size: 1_280_835_840,
            sha: "aaf42c8b7c3cab2bf3d69c355048d4a0ee9973d48f16c731c0520ee914699223",
        },
        needs: 5_500,
    },
    Small {
        id: "big",
        name: "Qwen3.5 4B",
        thing: Thing {
            url: "https://huggingface.co/unsloth/Qwen3.5-4B-GGUF/resolve/e87f176479d0855a907a41277aca2f8ee7a09523/Qwen3.5-4B-Q4_K_M.gguf",
            size: 2_740_937_888,
            sha: "00fe7986ff5f6b463e62455821146049db6f9313603938a70800d1fb69ef11a4",
        },
        needs: 11_000,
    },
];

impl Small {
    fn at(&self) -> PathBuf {
        folder().join("small").join(format!("{}.gguf", self.id))
    }

    fn there(&self) -> bool {
        self.thing.there(&self.at())
    }
}

fn of(id: &str) -> Option<&'static Small> {
    SMALL.iter().find(|s| s.id == id)
}

fn memory_mb(info: &str) -> u64 {
    let line = info.lines().find(|l| l.starts_with("MemTotal:")).unwrap_or_default();
    line.split_whitespace().nth(1).and_then(|n| n.parse::<u64>().ok()).unwrap_or(0) / 1024
}

/// The best one that leaves enough memory for everything else.
fn best(memory: u64) -> &'static Small {
    SMALL.iter().rev().find(|s| s.needs <= memory).unwrap_or(&SMALL[0])
}

fn here() -> u64 {
    memory_mb(&fs::read_to_string("/proc/meminfo").unwrap_or_default())
}

/// The one he uses: what you picked, or the best one that is on the disk.
fn settled() -> Option<&'static Small> {
    if !Path::new(PROGRAM).is_file() {
        return None;
    }
    let picked = fs::read_to_string(folder().join("small/which")).ok();
    picked.as_deref().and_then(|p| of(p.trim())).filter(|s| s.there()).or_else(|| SMALL.iter().rev().find(|s| s.there()))
}

pub fn state() -> Value {
    let (memory, using) = (here(), settled().map(|s| s.id));
    let one = |s: &Small| {
        json!({ "id": s.id, "name": s.name, "gb": (s.thing.size as f64 / 1e8).round() / 10.0, "there": s.there(), "fits": s.needs <= memory,
                "best": s.id == best(memory).id, "using": Some(s.id) == using })
    };
    json!({ "models": SMALL.iter().map(one).collect::<Vec<_>>(), "memory": (memory as f64 / 1024.0).ceil() })
}

/// Fetches one, and uses it from then on.
pub fn get(id: &str) -> Result<(), String> {
    if !Path::new(PROGRAM).is_file() {
        return Err("the thinking program is missing".into());
    }
    let small = of(id).unwrap_or_else(|| best(here()));
    small.thing.fetch(&small.at(), |p| crate::tell_later("small", json!({ "id": small.id, "percent": p })))?;
    choose(small.id)
}

pub fn choose(id: &str) -> Result<(), String> {
    let small = of(id).filter(|s| s.there()).ok_or("not here")?;
    rest();
    crate::pc::write_whole(&folder().join("small/which"), small.id.as_bytes())
}

pub fn drop_one(id: &str) {
    rest();
    if let Some(small) = of(id) {
        let _ = fs::remove_file(small.at());
        let _ = fs::remove_file(small.at().with_extension("part"));
    }
}

/// When somebody last asked it something. None: it is not running.
static USED: Mutex<Option<Instant>> = Mutex::new(None);

fn used() -> MutexGuard<'static, Option<Instant>> {
    USED.lock().unwrap_or_else(PoisonError::into_inner)
}

fn socket() -> PathBuf {
    crate::senses::runtime().join("lwk-small.sock")
}

/// Puts it to sleep, which gives its memory back.
pub fn rest() {
    *used() = None;
}

fn answers() -> bool {
    let Ok(mut s) = UnixStream::connect(socket()) else { return false };
    let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
    let mut text = [0; 64];
    s.write_all(b"GET /health HTTP/1.0\r\nHost: lwk\r\n\r\n").is_ok()
        && s.read(&mut text).is_ok_and(|n| String::from_utf8_lossy(&text[..n]).contains(" 200"))
}

/// Starts it if it is not running, and waits until it can think.
fn rise() -> Result<(), String> {
    let small = settled().ok_or("other:small")?;
    let model = small.at();
    {
        let mut used = used();
        if used.is_none() {
            let _ = fs::remove_file(socket());
            // It ends together with the thread that started it, so that one stays.
            thread::spawn(move || keep(&model));
        }
        *used = Some(Instant::now());
    }
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(120) {
        if answers() {
            return Ok(());
        }
        if used().is_none() {
            break;
        }
        thread::sleep(Duration::from_millis(150));
    }
    Err("other:small".into())
}

fn keep(model: &Path) {
    let threads = thread::available_parallelism().map_or(2, |n| n.get()).div_ceil(2).clamp(2, 8);
    let child = Command::new("nice")
        .args([
            "-n",
            "5",
            "setpriv",
            "--pdeathsig",
            "KILL",
            "--",
            PROGRAM,
            "--offline",
            "--no-ui",
            "--no-slots",
            "--log-disable",
            "--jinja",
        ])
        .args(["-c", "4096", "-np", "1", "-cram", "0", "--reasoning-budget", "0", "-t", &threads.to_string(), "--host"])
        .arg(socket())
        .arg("-m")
        .arg(model)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = child else { return rest() };
    while used().is_some_and(|t| t.elapsed() < FORGET_AFTER) {
        if child.try_wait().is_ok_and(|s| s.is_some()) {
            return rest();
        }
        thread::sleep(Duration::from_millis(300));
    }
    let _ = child.kill();
    let _ = child.wait();
    rest();
}

/// Reads who he is before the first question comes, which is most of the waiting.
pub fn wake(kind: Kind) {
    if kind != Kind::Local || settled().is_none() {
        return;
    }
    thread::spawn(|| {
        let _ = place(Kind::Local).and_then(|p| {
            let mut q = Question::new(Kind::Local, &brain::small(), vec![said("user", &[], "hi")]);
            (q.long, q.chat) = (1, true);
            q.ask(&p, &Mutex::new(None), || true, |_| {}).map(|_| ())
        });
    });
}

/// Is there any way out of this PC?
pub fn online() -> bool {
    let four = fs::read_to_string("/proc/net/route").unwrap_or_default();
    let six = fs::read_to_string("/proc/net/ipv6_route").unwrap_or_default();
    way_out(&four, &six)
}

fn way_out(four: &str, six: &str) -> bool {
    four.lines().skip(1).any(|l| l.split_whitespace().nth(1) == Some("00000000"))
        || six.lines().any(|l| {
            let w: Vec<&str> = l.split_whitespace().collect();
            w.len() > 9 && w[0].bytes().all(|b| b == b'0') && w[1] == "00" && w[9] != "lo"
        })
}

// ---- One question ----------------------------------------------------------------

struct Place {
    base: String,
    model: String,
    key: String,
    socket: Option<PathBuf>,
}

fn place(kind: Kind) -> Result<Place, String> {
    match kind {
        Kind::Local => {
            rise()?;
            Ok(Place { base: "http://lwk/v1".into(), model: "small".into(), key: String::new(), socket: Some(socket()) })
        }
        Kind::Own => {
            let (base, model, key) = own().ok_or("missing")?;
            Ok(Place { base, model, key, socket: None })
        }
    }
}

/// Pictures and files the way they want them.
fn part(block: &Value) -> Value {
    let s = &block["source"];
    match block["type"].as_str() {
        Some("image") => {
            let url = format!("data:{};base64,{}", s["media_type"].as_str().unwrap_or(""), s["data"].as_str().unwrap_or(""));
            json!({ "type": "image_url", "image_url": { "url": url } })
        }
        Some("document") => json!({ "type": "text", "text": "(a file this brain can't read. say so.)" }),
        _ => json!({ "type": "text", "text": block["text"].as_str().unwrap_or("") }),
    }
}

fn said(role: &str, extras: &[Value], text: &str) -> Value {
    if extras.is_empty() {
        return json!({ "role": role, "content": text });
    }
    let mut parts: Vec<Value> = extras.iter().map(part).collect();
    parts.push(json!({ "type": "text", "text": text }));
    json!({ "role": role, "content": parts })
}

/// What went wrong, in one word the page knows.
fn trouble(code: u16, words: &str) -> &'static str {
    let w = words.to_lowercase();
    match code {
        401 | 403 => "other:out",
        402 => "other:used",
        404 | 410 => "other:gone",
        429 if ["quota", "credit", "per day", "daily", "billing"].iter().any(|s| w.contains(s)) => "other:used",
        413 => "other:heavy",
        400 | 422 if w.contains("context") || w.contains("too long") || w.contains("too large") => "other:heavy",
        400 | 422 => "other:odd",
        _ => "other:busy",
    }
}

#[derive(Default, Clone)]
struct Call {
    id: String,
    name: String,
    args: String,
}

/// Puts an answer together while it streams in.
#[derive(Default)]
struct Answer {
    text: String,
    calls: Vec<Call>,
    rest: String,
    code: u16,
}

/// Some think out loud first, and that is not meant for anybody.
fn spoken(text: &str) -> &str {
    let t = text.trim_start();
    if let Some((_, after)) = t.split_once("</think>") {
        return after.trim_start();
    }
    if t.starts_with("<think>") || "<think>".starts_with(t) { "" } else { t }
}

impl Answer {
    /// Reads one line, and gives what is new in it.
    fn line(&mut self, line: &str) -> Option<String> {
        let line = line.trim();
        if let Some(data) = line.strip_prefix("data:") {
            let v: Value = serde_json::from_str(data.trim()).ok()?;
            if !v["error"].is_null() {
                self.rest += &v["error"].to_string();
                return None;
            }
            let delta = &v["choices"][0]["delta"];
            for c in delta["tool_calls"].as_array().into_iter().flatten() {
                let i = c["index"].as_u64().unwrap_or(0).min(20) as usize;
                if self.calls.len() <= i {
                    self.calls.resize(i + 1, Call::default());
                }
                let call = &mut self.calls[i];
                call.id += c["id"].as_str().unwrap_or("");
                call.name += c["function"]["name"].as_str().unwrap_or("");
                call.args += c["function"]["arguments"].as_str().unwrap_or("");
            }
            let before = spoken(&self.text).len();
            self.text += delta["content"].as_str()?;
            return spoken(&self.text).get(before..).filter(|m| !m.is_empty()).map(String::from);
        }
        if line.len() == 3 && line.bytes().all(|b| b.is_ascii_digit()) {
            self.code = line.parse().unwrap_or(0);
        } else if self.rest.len() < 20_000 {
            self.rest += line;
        }
        None
    }

    fn end(mut self) -> Result<Self, String> {
        self.calls.retain(|c| !c.name.is_empty());
        let nothing = spoken(&self.text).trim().is_empty() && self.calls.is_empty();
        match self.code {
            0 => Err(if nothing { "offline" } else { "other:busy" }.into()),
            200 if nothing => Err(if self.rest.is_empty() { "other:empty" } else { trouble(400, &self.rest) }.into()),
            200 => Ok(self),
            c => Err(trouble(c, &self.rest).into()),
        }
    }
}

struct Question {
    kind: Kind,
    past: Vec<Value>,
    tools: Vec<Value>,
    most: Duration,
    /// How many words at most, roughly.
    long: u32,
    json: bool,
    /// You are talking with him, so it has to be one of his answers.
    chat: bool,
}

impl Question {
    fn new(kind: Kind, system: &str, mut past: Vec<Value>) -> Self {
        past.insert(0, said("system", &[], system));
        Self {
            kind,
            past,
            tools: Vec::new(),
            most: Duration::from_secs(120),
            long: if kind == Kind::Local { 220 } else { 4000 },
            json: false,
            chat: false,
        }
    }

    fn body(&self, model: &str) -> Value {
        let mut body = json!({ "model": model, "messages": self.past, "stream": true });
        let small_talk = self.kind == Kind::Local && self.chat;
        if small_talk {
            let shown = SHOWN.iter().flat_map(|(you, him)| [said("user", &[], you), said("assistant", &[], him)]);
            let all = self.past.iter().take(1).cloned().chain(shown).chain(self.past.iter().skip(1).cloned());
            body["messages"] = all.collect();
            body["grammar"] = json!(RULES);
        }
        // What somebody else's brain allows is not known, so that one is only asked the plain way.
        if self.kind != Kind::Own {
            body["max_tokens"] = json!(self.long);
            body["temperature"] = json!(if small_talk { 0.3 } else { 0.6 });
            body["chat_template_kwargs"] = json!({ "enable_thinking": false });
        }
        if self.kind == Kind::Local && self.json {
            body["response_format"] = json!({ "type": "json_object" });
        }
        if !self.tools.is_empty() {
            body["tools"] = json!(self.tools);
        }
        body
    }

    /// `held` lets someone else stop it halfway.
    fn ask(
        &self,
        place: &Place,
        held: &Mutex<Option<Child>>,
        going: impl Fn() -> bool,
        mut tell: impl FnMut(&str),
    ) -> Result<Answer, String> {
        let letter = Letter::write(&self.body(&place.model))?;
        let mut c = Command::new("curl");
        c.args([
            "-q",
            "-g",
            "-sS",
            "-N",
            "--proto",
            "=http,https",
            "--connect-timeout",
            "20",
            "--max-time",
            &self.most.as_secs().to_string(),
        ]);
        c.args(["-w", "\n%{http_code}", "-H", "@-", "-H", "Content-Type: application/json", "-H", "Expect:", "--data-binary"]);
        c.arg(format!("@{}", letter.0.display()));
        if let Some(socket) = &place.socket {
            c.arg("--unix-socket").arg(socket);
        }
        let child =
            c.arg(format!("{}/chat/completions", place.base)).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
        let mut child = child.map_err(|e| e.to_string())?;
        // The key goes in through a pipe, never on the command line, where other programs could read it.
        let header = if place.key.is_empty() { String::new() } else { format!("Authorization: Bearer {}\n", place.key) };
        let _ = child.stdin.take().ok_or("no stdin")?.write_all(header.as_bytes());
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
        if self.kind == Kind::Local {
            let mut used = used();
            if used.is_some() {
                *used = Some(Instant::now());
            }
        }
        answer.end()
    }
}

// ---- Chatting --------------------------------------------------------------------

struct Chat {
    kind: Option<Kind>,
    turn: u64,
    system: String,
    past: Vec<Value>,
    used: Option<Instant>,
}

static CHAT: Mutex<Chat> = Mutex::new(Chat { kind: None, turn: 0, system: String::new(), past: Vec::new(), used: None });
static HELD: Mutex<Option<Child>> = Mutex::new(None);

fn chat() -> MutexGuard<'static, Chat> {
    CHAT.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Lets go of the oldest parts. It has to begin with a question.
fn lighten(past: &mut Vec<Value>, most: usize) {
    let weight = |v: &Value| v.to_string().len();
    let mut total: usize = past.iter().map(weight).sum();
    while past.len() > 1 && (total > most || past[0]["role"] != "user") {
        total -= weight(&past.remove(0));
    }
}

pub fn send(kind: Kind, text: &str, extras: &[Value], level: Access) -> Result<u64, String> {
    if !kind.ready() {
        return Err(if kind == Kind::Local { "other:small" } else { "missing" }.into());
    }
    if kind == Kind::Local && !extras.is_empty() {
        return Err("other:eyes".into());
    }
    hush();
    let level = kind.hands(level);
    let (turn, mut question) = {
        let mut chat = chat();
        if chat.kind != Some(kind) || chat.past.is_empty() || chat.used.is_some_and(|t| t.elapsed() > FORGET_AFTER) {
            (chat.kind, chat.system) = (Some(kind), kind.system(level));
            chat.past.clear();
        }
        chat.used = Some(Instant::now());
        chat.past.push(said("user", extras, text));
        lighten(&mut chat.past, if kind == Kind::Local { 5_000 } else { 14 << 20 });
        chat.turn = number();
        let mut q = Question::new(kind, &chat.system, chat.past.clone());
        q.tools = declared(level);
        q.chat = true;
        (chat.turn, q)
    };
    reach::begin(turn, level);
    thread::spawn(move || {
        let mine = || chat().turn == turn;
        let result = place(kind).and_then(|p| work(&mut question, &p, turn, mine));
        reach::end(turn);
        let mut chat = chat();
        if chat.turn != turn {
            return;
        }
        chat.used = Some(Instant::now());
        match &result {
            Ok(text) => chat.past.push(said("assistant", &[], text)),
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

fn declared(level: Access) -> Vec<Value> {
    let one = |t: Value| json!({ "type": "function", "function": { "name": t["name"], "description": t["description"], "parameters": t["takes"] } });
    reach::offered(level, true).into_iter().map(one).collect()
}

/// Answers, and uses his hands in between for as long as it takes.
fn work(question: &mut Question, place: &Place, turn: u64, mine: impl Fn() -> bool + Copy) -> Result<String, String> {
    for _ in 0..STEPS {
        let answer = question.ask(place, &HELD, mine, |more| {
            if mine() {
                tell(turn, "delta", more);
            }
        })?;
        if answer.calls.is_empty() {
            return Ok(spoken(&answer.text).to_string());
        }
        let calls = |c: &Call| json!({ "id": c.id, "type": "function", "function": { "name": c.name, "arguments": c.args } });
        question.past.push(json!({ "role": "assistant", "content": spoken(&answer.text), "tool_calls": answer.calls.iter().map(calls).collect::<Vec<_>>() }));
        forget_pictures(&mut question.past);
        let mut pictures = Vec::new();
        for call in &answer.calls {
            if !mine() {
                return Err("stopped".into());
            }
            let args = reach::plain(&serde_json::from_str(&call.args).unwrap_or_default());
            tell(turn, "step", &reach::step(&call.name, &args));
            let (text, seen) = result(reach::act(&call.name, &args, true));
            question.past.push(json!({ "role": "tool", "tool_call_id": call.id, "content": text }));
            pictures.extend(seen);
        }
        if !pictures.is_empty() {
            question.past.push(said("user", &pictures, "(the picture you asked for)"));
        }
    }
    Ok("[mood worried] i went in circles there, so i stopped. tell me what to look at?".into())
}

/// What came of it, in words, and the pictures beside it.
fn result(came: Result<Vec<Value>, String>) -> (String, Vec<Value>) {
    let (mut text, mut pictures) = (String::new(), Vec::new());
    for block in came.unwrap_or_else(|e| vec![json!({ "type": "text", "text": format!("failed: {e}") })]) {
        match block["type"].as_str() {
            Some("image") => {
                pictures.push(json!({ "type": "image", "source": { "media_type": block["mimeType"], "data": block["data"] } }));
            }
            _ => text += block["text"].as_str().unwrap_or(""),
        }
    }
    (if text.is_empty() { "done".into() } else { text }, pictures)
}

/// Only the newest picture of the screen is worth sending again and again.
fn forget_pictures(past: &mut [Value]) {
    for m in past.iter_mut().filter(|m| m["content"].as_array().is_some_and(|c| c.iter().any(|p| p["type"] == "image_url"))) {
        if m["content"][1]["text"] == "(the picture you asked for)" {
            m["content"] = json!("(an older picture of the screen)");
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

pub fn think(kind: Kind, system: &str, text: &str, extras: &[Value], most: Duration) -> Result<String, String> {
    if kind == Kind::Local && !extras.is_empty() {
        return Err("other:eyes".into());
    }
    // What it can hold is about three times as many letters as this.
    if kind == Kind::Local && system.len() + text.len() > 9_000 {
        return Err("other:heavy".into());
    }
    let mut q = Question::new(kind, system, vec![said("user", extras, text)]);
    q.most = if kind == Kind::Local { most.max(Duration::from_secs(240)) } else { most };
    (q.long, q.json) = (if kind == Kind::Local { 900 } else { 8000 }, system.contains("JSON"));
    q.ask(&place(kind)?, &Mutex::new(None), || true, |_| {}).map(|a| spoken(&a.text).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_goes_where_it_may() {
        assert_eq!(address("https://openrouter.ai/api/v1/"), Some("https://openrouter.ai/api/v1".into()));
        assert_eq!(address("http://localhost:11434/v1/chat/completions"), Some("http://localhost:11434/v1".into()));
        assert!(address("http://192.168.1.20:1234/v1").is_some() && address("http://[::1]:8080/v1").is_some());
        for bad in [
            "http://example.com/v1",
            "http://localhost.example.com/v1",
            "file:///etc/passwd",
            "https://",
            "https://a b",
            "http://x@localhost/",
            "",
        ] {
            assert!(address(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn reads_an_answer_as_it_comes() {
        let mut a = Answer::default();
        let say = |t: &str| format!("data: {}", json!({ "choices": [{ "delta": { "content": t } }] }));
        assert_eq!(a.line(&say("<thi")), None);
        assert_eq!(a.line(&say("nk>hmm")), None);
        assert_eq!(a.line(&say("</think>\n[mood")), Some("[mood".into()));
        assert_eq!(a.line(&say(" happy] hi")), Some(" happy] hi".into()));
        a.line("data: [DONE]");
        a.line("200");
        assert_eq!(a.end().map(|a| spoken(&a.text).to_string()), Ok("[mood happy] hi".into()));
        assert_eq!(Answer::default().end().err(), Some("offline".into()));
    }

    #[test]
    fn hears_what_he_wants_to_do() {
        let mut a = Answer::default();
        for c in [
            json!({ "index": 0, "id": "x1", "function": { "name": "press", "arguments": "{\"num" } }),
            json!({ "index": 0, "function": { "arguments": "ber\":3}" } }),
        ] {
            a.line(&format!("data: {}", json!({ "choices": [{ "delta": { "tool_calls": [c] } }] })));
        }
        a.line("200");
        let a = a.end().unwrap_or_default();
        assert_eq!((a.calls.len(), a.calls[0].name.as_str(), a.calls[0].args.as_str()), (1, "press", "{\"number\":3}"));
        let (text, seen) = result(Ok(vec![
            json!({ "type": "image", "data": "AA", "mimeType": "image/jpeg" }),
            json!({ "type": "text", "text": "the screen" }),
        ]));
        let mut past = vec![said("user", &seen, "(the picture you asked for)")];
        assert!(text == "the screen" && past[0]["content"][0]["image_url"]["url"] == "data:image/jpeg;base64,AA");
        forget_pictures(&mut past);
        assert!(!past[0].to_string().contains("AA"));
    }

    #[test]
    fn the_small_one_gets_no_hands() {
        assert!(declared(Kind::Local.hands(Access::Ask)).is_empty());
        assert!(!declared(Kind::Own.hands(Access::Ask)).is_empty());
        let q = Question::new(Kind::Own, "x", Vec::new()).body("m");
        assert!(q["max_tokens"].is_null() && Question::new(Kind::Local, "x", Vec::new()).body("m")["max_tokens"] == 220);
    }

    #[test]
    fn picks_one_that_fits() {
        assert_eq!(memory_mb("MemTotal:        7990000 kB\nMemFree: 1 kB\n"), 7802);
        assert_eq!([2_000, 7_802, 15_700].map(|m| best(m).id), ["tiny", "small", "big"]);
    }

    #[test]
    fn knows_when_there_is_no_way_out() {
        let head = "Iface\tDestination\tGateway\n";
        assert!(!way_out(head, "") && way_out(&format!("{head}wlan0\t00000000\t0101A8C0\n"), ""));
        assert!(!way_out(&format!("{head}wlan0\t0001A8C0\t00000000\n"), ""));
        let none = "00000000000000000000000000000000";
        assert!(way_out("", &format!("{none} 00 {none} 00 fe80 00000400 00000000 00000000 00000003 wlan0\n")));
        assert!(!way_out("", &format!("{none} 00 {none} 00 {none} ffffffff 00000001 00000000 00200200 lo\n")));
    }

    #[test]
    fn knows_what_went_wrong() {
        assert_eq!(
            (trouble(401, ""), trouble(429, "Too many requests"), trouble(429, "insufficient_quota")),
            ("other:out", "other:busy", "other:used")
        );
        assert_eq!(
            (trouble(400, "maximum context length"), trouble(404, ""), trouble(503, "")),
            ("other:heavy", "other:gone", "other:busy")
        );
    }

    #[test]
    fn forgets_the_oldest_first() {
        let mut past: Vec<Value> = (0..60).map(|i| said(if i % 2 == 0 { "user" } else { "assistant" }, &[], &i.to_string())).collect();
        past.push(said("user", &[], "last"));
        lighten(&mut past, 500);
        assert!(past.len() < 20 && past[0]["role"] == "user" && past[past.len() - 1]["content"] == "last");
    }
}
