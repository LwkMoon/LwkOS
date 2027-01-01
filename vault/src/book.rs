//! What is in a file with passwords, and how it changes. The file is one of
//! KeePass. KeePassXC encrypts and decrypts it; here it is a tree in memory.

use crate::tree::Node;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

const BIN: &str = "Recycle Bin";
/// The fields every entry has. The others are the ones of other apps, and are kept.
const FIELDS: [&str; 5] = ["Title", "UserName", "Password", "URL", "Notes"];
/// As many older versions of an entry as KeePass keeps.
const OLDER: usize = 10;

pub struct Book(pub Node);

/// Its number, its group, its fields, and how many files and older versions it has.
pub type Sum = (String, String, Vec<(String, String)>, usize, usize);

/// What somebody typed. Nothing for a field means: as it was.
#[derive(Default)]
pub struct Typed {
    pub title: Option<String>,
    pub user: Option<String>,
    pub password: Option<String>,
    pub url: Option<String>,
    pub notes: Option<String>,
    pub code: Option<String>,
}

fn field<'a>(entry: &'a Node, key: &str) -> &'a str {
    entry.kids.iter().find(|k| k.name == "String" && k.of("Key") == key).map_or("", |s| s.of("Value"))
}

fn set(entry: &mut Node, key: &str, value: &str) {
    if let Some(s) = entry.kids.iter_mut().find(|k| k.name == "String" && k.of("Key") == key) {
        s.need("Value").text = value.into();
        return;
    }
    let mut v = Node::said("Value", value);
    if matches!(key, "Password" | "otp") {
        v.with.push(("ProtectInMemory".into(), "True".into()));
    }
    // Before the history, where the other fields are.
    let at = entry.kids.iter().position(|k| matches!(k.name.as_str(), "Binary" | "AutoType" | "History")).unwrap_or(entry.kids.len());
    entry.kids.insert(at, Node::holding("String", vec![Node::said("Key", key), v]));
}

/// The secret of the codes: a whole address, or only the letters a website shows.
fn code(typed: &str, title: &str) -> Result<String, String> {
    let typed = typed.trim();
    if typed.is_empty() || typed.to_lowercase().starts_with("otpauth://totp/") {
        return Ok(typed.into());
    }
    let letters: String = typed.chars().filter(|c| !c.is_whitespace() && *c != '-').collect::<String>().to_uppercase();
    let bare = letters.trim_end_matches('=');
    if bare.len() < 8 || !bare.bytes().all(|b| b.is_ascii_uppercase() || (b'2'..=b'7').contains(&b)) {
        return Err("That is no key for codes. A website shows it below its picture, often as \"enter it by hand\".".into());
    }
    let name: String = title.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    Ok(format!("otpauth://totp/{name}?secret={bare}&period=30&digits=6"))
}

fn walk<'a>(group: &'a Node, name: &'a str, bin: &str, gone: bool, out: &mut Vec<(&'a Node, &'a str, bool)>) {
    for kid in &group.kids {
        match kid.name.as_str() {
            "Entry" => out.push((kid, name, gone)),
            "Group" => walk(kid, kid.of("Name"), bin, gone || (!bin.is_empty() && kid.of("UUID") == bin), out),
            _ => {}
        }
    }
}

fn find<'a>(group: &'a mut Node, id: &str) -> Option<&'a mut Node> {
    for kid in &mut group.kids {
        match kid.name.as_str() {
            "Entry" if kid.of("UUID") == id => return Some(kid),
            "Group" => {
                if let Some(e) = find(kid, id) {
                    return Some(e);
                }
            }
            _ => {}
        }
    }
    None
}

fn take(group: &mut Node, id: &str) -> Option<Node> {
    if let Some(at) = group.kids.iter().position(|k| k.name == "Entry" && k.of("UUID") == id) {
        return Some(group.kids.remove(at));
    }
    group.kids.iter_mut().filter(|k| k.name == "Group").find_map(|g| take(g, id))
}

fn sub<'a>(group: &'a mut Node, id: &str) -> Option<&'a mut Node> {
    if group.of("UUID") == id {
        return Some(group);
    }
    group.kids.iter_mut().filter(|k| k.name == "Group").find_map(|g| sub(g, id))
}

/// Groups and entries stand after everything that describes their group.
fn put(group: &mut Node, entry: Node) {
    let at = group.kids.iter().position(|k| k.name == "Group").unwrap_or(group.kids.len());
    group.kids.insert(at, entry);
}

impl Book {
    fn root(&mut self) -> Result<&mut Node, String> {
        let root = self.0.kids.iter_mut().find(|k| k.name == "Root").ok_or("This file has no beginning.")?;
        root.kids.iter_mut().find(|k| k.name == "Group").ok_or_else(|| "This file has no beginning.".into())
    }

    /// The group for what was removed, or nothing.
    fn bin(&self) -> String {
        let meta = self.0.kid("Meta");
        let id = meta.map_or("", |m| m.of("RecycleBinUUID"));
        // Only zeros: there is none yet.
        if id.trim_end_matches('=').bytes().all(|b| b == b'A') { String::new() } else { id.into() }
    }

    fn all(&self) -> Vec<(&Node, &str, bool)> {
        let mut out = Vec::new();
        if let Some(root) = self.0.kid("Root").and_then(|r| r.kid("Group")) {
            walk(root, "", &self.bin(), false, &mut out);
        }
        out
    }

    /// For the page: everything except the secrets.
    pub fn list(&self) -> Value {
        let all = self.all();
        let mut used: HashMap<&str, u32> = HashMap::new();
        for (e, _, gone) in &all {
            if !gone {
                *used.entry(field(e, "Password")).or_default() += 1;
            }
        }
        let mut list: Vec<Value> = all
            .iter()
            .map(|(e, group, gone)| {
                let password = field(e, "Password");
                let more: Vec<&str> = e
                    .kids
                    .iter()
                    .filter(|k| k.name == "String")
                    .map(|k| k.of("Key"))
                    .filter(|k| !FIELDS.contains(k) && *k != "otp")
                    .collect();
                json!({
                    "id": e.of("UUID"), "title": field(e, "Title"), "user": field(e, "UserName"), "url": field(e, "URL"),
                    "notes": field(e, "Notes"), "group": group, "gone": gone,
                    "has": !password.is_empty(), "code": !field(e, "otp").is_empty(),
                    "again": !password.is_empty() && used.get(password).is_some_and(|n| *n > 1),
                    "weak": !password.is_empty() && weak(password),
                    "older": e.kid("History").map_or(0, |h| h.kids.len()),
                    "files": e.kids.iter().filter(|k| k.name == "Binary").count(), "more": more,
                })
            })
            .collect();
        list.sort_by_key(|e| e["title"].as_str().unwrap_or("").to_lowercase());
        json!(list)
    }

    /// One secret: the password, or what makes the codes.
    pub fn secret(&self, id: &str, which: &str) -> Option<String> {
        let (entry, ..) = self.all().into_iter().find(|(e, ..)| e.of("UUID") == id)?;
        let key = match which {
            "password" => "Password",
            "code" => "otp",
            "user" => "UserName",
            _ => return None,
        };
        Some(field(entry, key).to_string()).filter(|s| !s.is_empty())
    }

    /// Changes an entry, or makes one if there is no `id`. Says which one it was.
    pub fn keep(&mut self, id: Option<&str>, typed: Typed) -> Result<String, String> {
        let now = now();
        let title = match id {
            Some(_) => typed.title.clone(),
            None => Some(typed.title.clone().unwrap_or_default()),
        };
        if title.as_ref().is_some_and(|t| t.trim().is_empty()) {
            return Err("It needs a name.".into());
        }
        let code = typed.code.as_deref().map(|c| code(c, title.as_deref().unwrap_or("LwkVault"))).transpose()?;
        let put_all = |entry: &mut Node| {
            let all = [
                ("Title", &title),
                ("UserName", &typed.user),
                ("Password", &typed.password),
                ("URL", &typed.url),
                ("Notes", &typed.notes),
                ("otp", &code),
            ];
            for (key, value) in all {
                let Some(value) = value else { continue };
                if key == "otp" && value.is_empty() {
                    entry.kids.retain(|k| !(k.name == "String" && k.of("Key") == "otp"));
                } else {
                    set(entry, key, value);
                }
            }
        };
        let root = self.root()?;
        if let Some(id) = id {
            let entry = find(root, id).ok_or("It is not there any more.")?;
            let mut before = entry.clone();
            before.kids.retain(|k| k.name != "History");
            put_all(entry);
            let times = entry.need("Times");
            times.need("LastModificationTime").text = now.clone();
            let history = entry.need("History");
            history.kids.push(before);
            let over = history.kids.len().saturating_sub(OLDER);
            history.kids.drain(..over);
            return Ok(id.into());
        }
        let id = fresh()?;
        let times = [
            ("CreationTime", now.as_str()),
            ("LastModificationTime", &now),
            ("LastAccessTime", &now),
            ("ExpiryTime", &now),
            ("Expires", "False"),
            ("UsageCount", "0"),
            ("LocationChanged", &now),
        ];
        let mut entry = Node::holding(
            "Entry",
            vec![
                Node::said("UUID", &id),
                Node::said("IconID", "0"),
                Node::holding("Times", times.iter().map(|(k, v)| Node::said(k, v)).collect()),
            ],
        );
        for key in FIELDS {
            set(&mut entry, key, "");
        }
        put_all(&mut entry);
        put(root, entry);
        Ok(id)
    }

    /// To the recycle bin. What is there already goes for good.
    pub fn remove(&mut self, id: &str) -> Result<(), String> {
        let gone = self.all().iter().find(|(e, ..)| e.of("UUID") == id).ok_or("It is not there any more.")?.2;
        let mut bin = self.bin();
        let now = now();
        let root = self.root()?;
        let entry = take(root, id).ok_or("It is not there any more.")?;
        if gone {
            let root = self.0.need("Root");
            let note = vec![Node::said("UUID", id), Node::said("DeletionTime", &now)];
            root.need("DeletedObjects").kids.push(Node::holding("DeletedObject", note));
            return Ok(());
        }
        if bin.is_empty() || sub(root, &bin).is_none() {
            bin = fresh()?;
            let group = vec![
                Node::said("UUID", &bin),
                Node::said("Name", BIN),
                Node::said("IconID", "43"),
                Node::said("EnableAutoType", "false"),
                Node::said("EnableSearching", "false"),
            ];
            root.kids.push(Node::holding("Group", group));
            let meta = self.0.need("Meta");
            meta.need("RecycleBinEnabled").text = "True".into();
            meta.need("RecycleBinUUID").text = bin.clone();
            meta.need("RecycleBinChanged").text = now;
        }
        let root = self.root()?;
        put(sub(root, &bin).ok_or("This file has no recycle bin.")?, entry);
        Ok(())
    }

    /// These fields of everything that was not removed.
    pub fn all_of(&self, keys: &[&str]) -> Vec<Vec<String>> {
        self.all().iter().filter(|e| !e.2).map(|(e, ..)| keys.iter().map(|k| field(e, k).to_string()).collect()).collect()
    }

    /// Out of the recycle bin again.
    pub fn back(&mut self, id: &str) -> Result<(), String> {
        let root = self.root()?;
        let entry = take(root, id).ok_or("It is not there any more.")?;
        put(root, entry);
        Ok(())
    }

    /// What has to be the same after it was written: every entry with its fields and files.
    pub fn sums(&self) -> Vec<Sum> {
        let one = |e: &Node, group: &str| {
            let mut fields: Vec<(String, String)> =
                e.kids.iter().filter(|k| k.name == "String").map(|k| (k.of("Key").into(), k.of("Value").into())).collect();
            fields.retain(|f| !f.1.is_empty());
            fields.sort();
            let files = e.kids.iter().filter(|k| k.name == "Binary").count();
            (e.of("UUID").to_string(), group.to_string(), fields, files, e.kid("History").map_or(0, |h| h.kids.len()))
        };
        let mut all: Vec<_> = self.all().into_iter().map(|(e, group, _)| one(e, group)).collect();
        all.sort();
        all
    }
}

/// Short, or only one kind of letters.
pub fn weak(password: &str) -> bool {
    let has = |f: fn(char) -> bool| usize::from(password.chars().any(f));
    let kinds = has(|c| c.is_lowercase()) + has(|c| c.is_uppercase()) + has(|c| c.is_ascii_digit()) + has(|c| !c.is_alphanumeric());
    let long = password.chars().count();
    long < 10 || (long < 16 && kinds < 3)
}

/// 16 random bytes, the way KeePass writes them.
fn fresh() -> Result<String, String> {
    let mut bytes = [0u8; 16];
    let mut from = std::fs::File::open("/dev/urandom").map_err(|e| e.to_string())?;
    std::io::Read::read_exact(&mut from, &mut bytes).map_err(|e| e.to_string())?;
    Ok(base64(&bytes))
}

fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for three in bytes.chunks(3) {
        let n = (0..3).fold(0u32, |n, i| (n << 8) | u32::from(three.get(i).copied().unwrap_or(0)));
        for i in 0..4 {
            out.push(if i <= three.len() { LETTERS[(n >> (18 - 6 * i)) as usize & 63] as char } else { '=' });
        }
    }
    out
}

fn now() -> String {
    when(SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()))
}

/// Seconds since 1970 as KeePass writes them.
fn when(secs: u64) -> String {
    let (days, rest) = (secs as i64 / 86400, secs % 86400);
    // From the days to the date, as Howard Hinnant worked it out.
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (day, month) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z", rest / 3600, rest / 60 % 60, rest % 60)
}

/// The list that a browser writes when it is asked for its passwords.
pub fn sheet(text: &str) -> Result<Vec<Typed>, String> {
    let mut rows = rows(text.trim_start_matches('\u{feff}')).into_iter();
    let head: Vec<String> = rows.next().unwrap_or_default().iter().map(|h| h.trim().to_lowercase()).collect();
    let at = |names: &[&str]| names.iter().find_map(|n| head.iter().position(|h| h == n));
    let password = at(&["password", "login_password"]).ok_or("There are no passwords in that file.")?;
    let (title, url) = (at(&["name", "title"]), at(&["url", "login_uri", "website"]));
    let (user, notes) = (at(&["username", "login_username", "user name", "user"]), at(&["note", "notes", "comment"]));
    let code = at(&["otpauth", "login_totp", "totp"]);
    let mut all = Vec::new();
    for row in rows {
        let get = |i: Option<usize>| i.and_then(|i| row.get(i)).map(|s| s.to_string()).unwrap_or_default();
        let (password, url) = (get(Some(password)), get(url));
        if password.is_empty() && get(user).is_empty() {
            continue;
        }
        let host = url.split("://").last().unwrap_or("").split('/').next().unwrap_or("").trim_start_matches("www.").to_string();
        let title = [get(title), host, get(user), "Without a name".into()].into_iter().find(|t| !t.trim().is_empty());
        all.push(Typed {
            title,
            user: Some(get(user)),
            password: Some(password),
            url: Some(url),
            notes: Some(get(notes)),
            code: Some(get(code)).filter(|c| !c.is_empty()),
        });
    }
    Ok(all)
}

/// Commas between, quotes around what has commas or lines, and two quotes for one.
fn rows(text: &str) -> Vec<Vec<String>> {
    let (mut all, mut row, mut cell) = (Vec::new(), Vec::new(), String::new());
    let (mut inside, mut letters) = (false, text.chars().peekable());
    while let Some(c) = letters.next() {
        match c {
            '"' if inside && letters.peek() == Some(&'"') => {
                letters.next();
                cell.push('"');
            }
            '"' => inside = !inside,
            ',' if !inside => row.push(std::mem::take(&mut cell)),
            '\r' if !inside => {}
            '\n' if !inside => {
                row.push(std::mem::take(&mut cell));
                all.push(std::mem::take(&mut row));
            }
            c => cell.push(c),
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        all.push(row);
    }
    all
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub const SMALL: &str = "<KeePassFile><Meta><Generator>KeePassXC</Generator><RecycleBinEnabled>True</RecycleBinEnabled>\
        <RecycleBinUUID>AAAAAAAAAAAAAAAAAAAAAA==</RecycleBinUUID></Meta><Root><Group><UUID>cm9vdHJvb3Ryb290cm9vdA==</UUID><Name>Passwords</Name>\
        <Entry><UUID>b25lb25lb25lb25lb25lMQ==</UUID><Times><LastModificationTime>aaaa</LastModificationTime></Times>\
        <String><Key>Title</Key><Value>Bank</Value></String><String><Key>Password</Key><Value ProtectInMemory=\"True\">a&lt;b</Value></String>\
        <String><Key>PIN</Key><Value>1234</Value></String><Binary><Key>a.txt</Key><Value Ref=\"0\"/></Binary></Entry>\
        <Group><UUID>Z3JvdXBncm91cGdyb3VwMQ==</UUID><Name>Games</Name></Group></Group><DeletedObjects/></Root></KeePassFile>";

    fn typed(title: &str, password: &str) -> Typed {
        Typed { title: Some(title.into()), password: Some(password.into()), ..Typed::default() }
    }

    #[test]
    fn entries_come_change_and_go() {
        let mut book = Book(Node::read(SMALL).unwrap());
        let bank = "b25lb25lb25lb25lb25lMQ==";
        assert_eq!(book.secret(bank, "password").as_deref(), Some("a<b"));
        assert!(book.list()[0]["weak"] == true && book.list()[0]["files"] == 1 && book.list()[0]["more"][0] == "PIN");
        assert!(
            !book.list().to_string().contains("a<b") && !book.list().to_string().contains("1234"),
            "the page gets no secrets in the list"
        );

        let id = book.keep(None, typed("Moon", "a<b")).unwrap();
        assert!(book.list().as_array().unwrap().iter().all(|e| e["again"] == true));
        assert_eq!(id.len(), 24);
        book.keep(Some(bank), Typed { password: Some("New & long 12345!".into()), ..Typed::default() }).unwrap();
        assert_eq!(book.secret(bank, "password").as_deref(), Some("New & long 12345!"));
        let entry = find(book.root().unwrap(), bank).unwrap();
        assert!(field(entry, "Title") == "Bank" && field(entry, "PIN") == "1234");
        assert_eq!(field(&entry.kid("History").unwrap().kids[0], "Password"), "a<b");
        assert!(entry.of("Times").is_empty() && entry.kid("Times").unwrap().of("LastModificationTime").ends_with('Z'));
        for i in 0..15 {
            book.keep(Some(bank), typed("Bank", &i.to_string())).unwrap();
        }
        assert_eq!(find(book.root().unwrap(), bank).unwrap().kid("History").unwrap().kids.len(), OLDER);

        // Into the bin, back, and for good.
        book.remove(&id).unwrap();
        let gone = |b: &Book| b.all().iter().filter(|e| e.2).count();
        assert_eq!((gone(&book), book.all().len()), (1, 2));
        book.back(&id).unwrap();
        assert_eq!(gone(&book), 0);
        book.remove(&id).unwrap();
        book.remove(&id).unwrap();
        assert_eq!(book.all().len(), 1);
        assert_eq!(book.0.kid("Root").unwrap().kid("DeletedObjects").unwrap().kids.len(), 1);
        assert!(book.remove(&id).is_err() && book.keep(Some(&id), typed("x", "y")).is_err() && book.keep(None, typed(" ", "y")).is_err());
        let again = Book(Node::read(std::str::from_utf8(&book.0.write().unwrap()).unwrap()).unwrap());
        assert_eq!(again.sums(), book.sums());
    }

    #[test]
    fn keys_for_codes() {
        assert_eq!(code("jbsw y3dp-ehpk 3pxp", "My Bank").unwrap(), "otpauth://totp/My-Bank?secret=JBSWY3DPEHPK3PXP&period=30&digits=6");
        assert_eq!(code(" otpauth://totp/a?secret=B ", "x").unwrap(), "otpauth://totp/a?secret=B");
        assert!(code("123456", "x").is_err() && code("", "x").unwrap().is_empty());
    }

    #[test]
    fn lists_of_browsers() {
        let text = "\u{feff}name,url,username,password,note\r\n\"GitHub, Inc\",https://github.com/login,moon,\"p\"\"a,\nss\",\r\n,https://www.example.org/x,me,pw,hi\n,,,,\n";
        let all = sheet(text).unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!((all[0].title.as_deref(), all[0].password.as_deref()), (Some("GitHub, Inc"), Some("p\"a,\nss")));
        assert_eq!((all[1].title.as_deref(), all[1].notes.as_deref()), (Some("example.org"), Some("hi")));
        assert!(sheet("a,b\n1,2").is_err() && sheet("").is_err());
    }

    #[test]
    fn dates_and_letters() {
        assert_eq!(when(0), "1970-01-01T00:00:00Z");
        assert_eq!(when(1_709_210_096), "2024-02-29T12:34:56Z");
        assert_eq!((base64(b"Man"), base64(b"Ma"), base64(b"M")), ("TWFu".into(), "TWE=".into(), "TQ==".into()));
        assert!(weak("password") && weak("onlysmallletters"[..12].into()) && !weak("Abc123!defgh") && !weak("correct horse battery"));
    }
}
