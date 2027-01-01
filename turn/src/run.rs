//! Does what the plan says: next to the old file, without ever touching it.

use crate::kinds::{self, Kind, kind};
use crate::plan::{self, No, Plan, Step, Wish, stem};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;

/// One file on its way, or many that become one.
pub struct Job {
    pub id: u64,
    pub files: Vec<PathBuf>,
    pub goal: String,
    pub wish: Wish,
    /// In thousandths. Nobody knows how far some are.
    pub far: AtomicU32,
    pub stop: AtomicBool,
    pub state: Mutex<State>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Waits,
    Works,
    Done(PathBuf),
    Failed(String),
}

#[derive(Default)]
pub struct Shop {
    jobs: Mutex<Vec<Arc<Job>>>,
    /// How many are worked on, and a word when one is over.
    busy: Mutex<usize>,
    over: Condvar,
    next: AtomicU64,
}

pub fn lock<T>(at: &Mutex<T>) -> MutexGuard<'_, T> {
    at.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Job {
    pub fn state(&self) -> State {
        lock(&self.state).clone()
    }

    pub fn told(&self) -> Value {
        let (state, word, made) = match self.state() {
            State::Waits => ("waits", String::new(), None),
            State::Works => ("works", String::new(), None),
            State::Done(at) => ("done", String::new(), Some(at)),
            State::Failed(why) => ("failed", why, None),
        };
        let size = |p: &Path| fs::metadata(p).ok().filter(fs::Metadata::is_file).map(|m| m.len());
        json!({
            "id": self.id,
            "files": self.files,
            "goal": self.goal,
            "state": state,
            "word": word,
            "far": self.far.load(Relaxed),
            "before": self.files.iter().filter_map(|f| size(f)).sum::<u64>(),
            "after": made.as_deref().and_then(size),
            "made": made,
        })
    }
}

/// So many at once. Videos and papers take all of the processor by themselves.
fn hands() -> usize {
    thread::available_parallelism().map_or(2, |n| n.get()).clamp(1, 8)
}

fn weight(job: &Job) -> usize {
    let heavy = job
        .files
        .first()
        .is_some_and(|f| matches!(kind(&f.to_string_lossy()), Some(Kind::Video | Kind::Text | Kind::Sheet | Kind::Slides)));
    if heavy { hands().div_ceil(2) } else { 1 }
}

impl Shop {
    /// One job for each file, or one for all of them together.
    pub fn add(self: &Arc<Self>, files: Vec<PathBuf>, goal: &str, wish: &Wish) -> Vec<Arc<Job>> {
        let together = goal == "one"
            || (files.len() > 1
                && ["zip", "7z", "tar.gz", "tar.xz", "tar.zst"].contains(&goal)
                && !files.iter().all(|f| kind(&f.to_string_lossy()) == Some(Kind::Archive)));
        let parts: Vec<Vec<PathBuf>> = if together { vec![files] } else { files.into_iter().map(|f| vec![f]).collect() };
        let new: Vec<Arc<Job>> = parts
            .into_iter()
            .map(|files| {
                Arc::new(Job {
                    id: self.next.fetch_add(1, Relaxed) + 1,
                    files,
                    goal: goal.into(),
                    wish: wish.clone(),
                    far: AtomicU32::new(0),
                    stop: AtomicBool::new(false),
                    state: Mutex::new(State::Waits),
                })
            })
            .collect();
        lock(&self.jobs).extend(new.iter().cloned());
        let (shop, jobs) = (self.clone(), new.clone());
        thread::spawn(move || {
            for job in jobs {
                let need = weight(&job).min(hands());
                let mut busy =
                    shop.over.wait_while(lock(&shop.busy), |busy| *busy + need > hands()).unwrap_or_else(PoisonError::into_inner);
                *busy += need;
                drop(busy);
                let shop = shop.clone();
                thread::spawn(move || {
                    work(&job);
                    *lock(&shop.busy) -= need;
                    shop.over.notify_all();
                });
            }
        });
        new
    }

    pub fn all(&self) -> Vec<Arc<Job>> {
        lock(&self.jobs).clone()
    }

    pub fn busy(&self) -> bool {
        lock(&self.jobs).iter().any(|j| matches!(j.state(), State::Waits | State::Works))
    }

    pub fn stop(&self, id: Option<u64>) {
        for j in lock(&self.jobs).iter().filter(|j| id.is_none_or(|id| id == j.id)) {
            j.stop.store(true, Relaxed);
        }
    }

    /// Takes the finished ones off the list.
    pub fn clear(&self) {
        lock(&self.jobs).retain(|j| matches!(j.state(), State::Waits | State::Works));
    }
}

fn work(job: &Job) {
    if job.stop.load(Relaxed) {
        *lock(&job.state) = State::Failed("Stopped.".into());
        return;
    }
    *lock(&job.state) = State::Works;
    let end = match turn(job) {
        Ok(made) => State::Done(made),
        Err(_) if job.stop.load(Relaxed) => State::Failed("Stopped.".into()),
        Err(why) => State::Failed(why),
    };
    *lock(&job.state) = end;
}

/// A folder for what is not ready yet. It goes away whatever happens.
struct Temp(PathBuf);

impl Temp {
    /// Where the finished file goes, so that it only has to get its name there.
    fn new(at: &Path, id: u64) -> Result<Self, String> {
        let to = at.join(format!(".lwkturn-{}-{id}", std::process::id()));
        fs::create_dir_all(at).and_then(|()| fs::create_dir(&to)).map_err(|e| match e.kind() {
            std::io::ErrorKind::PermissionDenied => "Nothing can be written in this folder. Choose another one for what is made.".into(),
            _ => e.to_string(),
        })?;
        Ok(Self(to))
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn turn(job: &Job) -> Result<PathBuf, String> {
    let first = job.files.first().ok_or("There is no file.")?;
    for f in &job.files {
        if !f.exists() {
            return Err(format!("{} is not there any more.", f.file_name().unwrap_or_default().to_string_lossy()));
        }
    }
    let home = if job.wish.folder.is_absolute() { job.wish.folder.clone() } else { first.parent().unwrap_or(Path::new("/")).to_path_buf() };
    let temp = Temp::new(&home, job.id)?;
    let plan = plan::plan(&job.files, &job.goal, &job.wish, &temp.0).map_err(|no| match no {
        No::Office => "It needs LibreOffice, which is not here yet.".to_string(),
        No::Why(why) => why,
    })?;
    if plan::office(&plan) && !office() {
        return Err("It needs LibreOffice, which is not here yet.".into());
    }
    follow(job, &plan, &temp.0)?;
    if !plan.made.exists() {
        return Err("Nothing came out of it. The file may be damaged.".into());
    }
    place(&plan.made, &home, &plan.name).map_err(|e| e.to_string())
}

pub fn office() -> bool {
    Path::new("/usr/bin/soffice").exists()
}

fn follow(job: &Job, plan: &Plan, temp: &Path) -> Result<(), String> {
    for step in &plan.steps {
        run(job, step, temp)?;
    }
    Ok(())
}

/// Seconds of a video or a song.
fn long(file: &std::ffi::OsStr) -> Option<f64> {
    let out = Command::new("ffprobe")
        .args(["-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0"])
        .arg(file)
        .stdin(Stdio::null())
        .output()
        .ok()?;
    String::from_utf8_lossy(&out.stdout).trim().parse().ok().filter(|s: &f64| *s > 0.0)
}

fn seconds(text: &str) -> f64 {
    text.split(':').fold(0.0, |all, p| all * 60.0 + p.parse::<f64>().unwrap_or(0.0))
}

fn run(job: &Job, step: &Step, temp: &Path) -> Result<(), String> {
    let after = |flag: &str| step.args.iter().position(|a| a == flag).and_then(|i| step.args.get(i + 1));
    let total = if step.program == "ffmpeg" {
        let text = |f| after(f).map(|t| seconds(&t.to_string_lossy()));
        let to = text("-to").or_else(|| after("-i").and_then(|f| long(f)));
        to.map(|t| (t - text("-ss").unwrap_or(0.0)).max(0.1))
    } else {
        None
    };
    let mut c = Command::new(step.program);
    c.args(&step.args).current_dir(temp).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    // It is work for the background, whatever you do meanwhile goes first.
    c.env("TMPDIR", temp).env("MAGICK_TEMPORARY_PATH", temp).env("OMP_NUM_THREADS", "2").env("LC_ALL", "C.UTF-8");
    std::os::unix::process::CommandExt::process_group(&mut c, 0);
    let mut child = c.spawn().map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => format!("{} is missing. Repair LwkOS in LwkSettings.", step.program),
        _ => e.to_string(),
    })?;
    let _ = Command::new("renice").args(["-n", "10", "-g", &child.id().to_string()]).stdout(Stdio::null()).stderr(Stdio::null()).status();
    let bad = child.stderr.take().map(|mut e| {
        thread::spawn(move || {
            let mut all = Vec::new();
            let _ = e.read_to_end(&mut all);
            String::from_utf8_lossy(&all).into_owned()
        })
    });
    let out = child.stdout.take();
    thread::scope(|s| {
        s.spawn(|| {
            for line in out.into_iter().flat_map(|o| BufReader::new(o).lines()).map_while(Result::ok) {
                if let Some(far) = far(&line, total) {
                    job.far.store((far * 1000.0) as u32, Relaxed);
                }
            }
        });
        wait(job, &mut child)
    })?;
    let done = child.wait().map_err(|e| e.to_string())?;
    let bad = bad.and_then(|b| b.join().ok()).unwrap_or_default();
    if done.success() { Ok(()) } else { Err(why(step.program, &bad)) }
}

fn wait(job: &Job, child: &mut Child) -> Result<(), String> {
    loop {
        if child.try_wait().map_err(|e| e.to_string())?.is_some() {
            return Ok(());
        }
        if job.stop.load(Relaxed) {
            let _ = Command::new("kill").args(["-KILL", "--", &format!("-{}", child.id())]).status();
            let _ = child.wait();
            return Err("Stopped.".into());
        }
        thread::sleep(std::time::Duration::from_millis(40));
    }
}

/// How far it is, from what the programs say.
fn far(line: &str, total: Option<f64>) -> Option<f64> {
    if let (Some(at), Some(total)) = (line.strip_prefix("out_time_us="), total) {
        return at.parse::<f64>().ok().map(|at| (at / 1e6 / total).clamp(0.0, 1.0));
    }
    let v: Value = serde_json::from_str(line).ok()?;
    Some((v["done"].as_f64()? / v["of"].as_f64()?.max(1.0)).clamp(0.0, 1.0))
}

/// What went wrong, in words.
fn why(program: &str, bad: &str) -> String {
    let has = |t: &str| bad.contains(t);
    if has("No space left") {
        return "The disk is full.".into();
    }
    match program {
        // That one speaks to people already.
        plan::HAND if !has("Traceback") => bad.trim().lines().last().unwrap_or("It did not work.").into(),
        "ffmpeg" if has("matches no streams") => "There is no such thing in this file: no sound, or no subtitles.".into(),
        "ffmpeg" if has("Invalid data found") || has("moov atom not found") => {
            "This file is damaged, or it is something else than its name says.".into()
        }
        "bsdtar" if has("assphrase") || has("ncrypted") => "It is locked with a password. Open it in LwkExplorer.".into(),
        "bsdtar" => "This archive is damaged, or nobody can open it.".into(),
        _ => {
            eprintln!("lwkturn: {program}: {bad}");
            let last = bad.trim().lines().last().unwrap_or("").trim().chars().take(140).collect::<String>();
            if last.is_empty() { "It did not work. The file may be damaged.".into() } else { format!("It did not work: {last}") }
        }
    }
}

/// Gives it its name. What is there already stays.
fn place(made: &Path, home: &Path, name: &str) -> std::io::Result<PathBuf> {
    let (bare, end) = if made.is_dir() { (name.to_string(), String::new()) } else { (stem(name), name[stem(name).len()..].to_string()) };
    for n in 1..10_000 {
        let to = home.join(if n == 1 { format!("{bare}{end}") } else { format!("{bare} ({n}){end}") });
        if made.is_dir() {
            match fs::create_dir(&to) {
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                other => other?,
            }
            // Over an empty folder that is allowed.
            fs::rename(made, &to)?;
            return Ok(to);
        }
        // A link never takes the place of something else. Some disks know none.
        match fs::hard_link(made, &to) {
            Ok(()) => return Ok(to),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(_) if to.exists() => {}
            Err(_) => return fs::rename(made, &to).map(|()| to),
        }
    }
    Err(std::io::Error::other("There are too many with this name."))
}

/// What the window wants to know about files: what each of them is, and what all of them can become.
pub fn about(files: &[PathBuf]) -> Value {
    let names: Vec<String> = files.iter().map(|f| f.file_name().unwrap_or_default().to_string_lossy().into_owned()).collect();
    let list: Vec<Value> = files
        .iter()
        .zip(&names)
        .map(|(f, n)| json!({ "file": f, "name": n, "kind": kind(n).map(|k| format!("{k:?}")), "size": fs::metadata(f).map_or(0, |m| m.len()) }))
        .collect();
    let goals: Vec<Value> =
        kinds::common(names.iter().map(String::as_str)).iter().map(|g| json!({ "id": g.0, "name": g.1, "word": g.2 })).collect();
    json!({ "files": list, "goals": goals, "office": office() })
}

/// What you always want in the same way: a name, a goal and a wish.
pub fn presets() -> BTreeMap<String, Value> {
    fs::read_to_string(home().join("presets.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// Keeps one, or forgets it.
pub fn keep(name: &str, preset: Value) -> Result<(), String> {
    if name.is_empty() {
        return Err("It needs a name.".into());
    }
    let mut all = presets();
    if preset.is_null() {
        all.remove(name);
    } else {
        all.insert(name.chars().take(40).collect(), preset);
    }
    fs::create_dir_all(home()).and_then(|()| fs::write(home().join("presets.json"), json!(all).to_string())).map_err(|e| e.to_string())
}

pub fn home() -> PathBuf {
    let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute());
    config.or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config"))).unwrap_or_else(|| "/tmp".into()).join("lwkturn")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_how_far_it_is() {
        assert_eq!(far("out_time_us=5000000", Some(10.0)), Some(0.5));
        assert_eq!(far("out_time_us=N/A", Some(10.0)), None);
        assert_eq!(far(r#"{"done": 1, "of": 4}"#, None), Some(0.25));
        assert_eq!((seconds("1:30"), seconds("0:00:02.5"), seconds("7")), (90.0, 2.5, 7.0));
    }

    #[test]
    fn nothing_is_written_over() {
        let home = std::env::temp_dir().join(format!("lwkturn-place-{}", std::process::id()));
        fs::create_dir_all(home.join("t")).unwrap();
        fs::write(home.join("moon.jpg"), "old").unwrap();
        fs::write(home.join("t/out.jpg"), "new").unwrap();
        assert_eq!(place(&home.join("t/out.jpg"), &home, "moon.jpg").unwrap(), home.join("moon (2).jpg"));
        assert_eq!(fs::read_to_string(home.join("moon.jpg")).unwrap(), "old");
        fs::create_dir_all(home.join("t/out")).unwrap();
        fs::write(home.join("t/out/1.png"), "x").unwrap();
        fs::create_dir(home.join("a.b")).unwrap();
        assert_eq!(place(&home.join("t/out"), &home, "a.b").unwrap(), home.join("a.b (2)"));
        assert!(home.join("a.b (2)/1.png").exists());
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn speaks_like_a_person() {
        assert_eq!(
            why("ffmpeg", "x\nStream map '' matches no streams."),
            "There is no such thing in this file: no sound, or no subtitles."
        );
        assert_eq!(why(plan::HAND, "It is locked.\n"), "It is locked.");
        assert!(why("magick", "").contains("damaged"));
    }
}
