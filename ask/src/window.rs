//! The window with the question. It ends with 0 only if polkit's helper said yes.

use crate::card::card;
use futures_channel::oneshot;
use gtk::glib;
use gtk::prelude::*;
use serde_json::Value;
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Command, Stdio, exit};
use std::rc::Rc;
use std::thread;

const HELPERS: [&str; 2] = ["/usr/lib/polkit-1/polkit-agent-helper-1", "/usr/libexec/polkit-agent-helper-1"];

pub fn run() -> ! {
    let mut text = String::new();
    let read = std::io::stdin().read_to_string(&mut text);
    let words: Value = serde_json::from_str(&text).unwrap_or_default();
    if read.is_err() || words["cookie"].as_str().is_none() || gtk::init().is_err() {
        exit(2);
    }
    let word = |key: &str| words[key].as_str().unwrap_or("").to_string();
    let (user, cookie) = (word("user"), word("cookie"));

    let who = match word("app") {
        app if app.is_empty() => format!("With the password of {user}"),
        app => format!("{app} asks, and it takes the password of {user}"),
    };
    let (what, more) = question(&word("message"));
    let card = Rc::new(card(&what, &format!("{more}{who}"), "Not now", "Allow"));
    let field = gtk::Entry::new();
    field.set_visibility(false);
    field.set_input_purpose(gtk::InputPurpose::Password);
    field.set_placeholder_text(Some("Password"));
    field.set_margin_top(8);
    card.inside.add(&field);
    if std::path::Path::new("/run/live").exists() {
        card.say("On a stick the password is: live", false);
    }
    let send = {
        let (field, card) = (field.clone(), card.clone());
        move || {
            if field.text().is_empty() || !field.is_sensitive() {
                return;
            }
            let (password, user, cookie) = (field.text().to_string(), user.clone(), cookie.clone());
            field.set_sensitive(false);
            card.yes.set_sensitive(false);
            card.say("Checking", false);
            let (done, answer) = oneshot::channel();
            thread::spawn(move || done.send(check(&user, &cookie, &password)));
            let (field, card) = (field.clone(), card.clone());
            glib::MainContext::default().spawn_local(async move {
                let why = match answer.await {
                    Ok(Ok(())) => exit(0),
                    Ok(Err(why)) => why,
                    Err(_) => "That did not work".into(),
                };
                card.say(&why, true);
                field.set_text("");
                field.set_sensitive(true);
                card.yes.set_sensitive(true);
                field.grab_focus();
            });
        }
    };
    let also = send.clone();
    field.connect_activate(move |_| also());
    card.yes.connect_clicked(move |_| send());
    card.window.show_all();
    field.grab_focus();
    gtk::main();
    exit(1)
}

/// What polkit says is often long. The second half only says that it takes a password, which one can see.
fn sentence(message: &str) -> String {
    let short = message
        .strip_prefix("Authentication is required to ")
        .or_else(|| message.strip_prefix("Authentication is needed to "))
        .map(|rest| rest.trim_end_matches('.').to_string());
    match short {
        Some(rest) => {
            let mut letters = rest.chars();
            letters.next().map_or(String::new(), |first| format!("{}{}?", first.to_uppercase(), letters.as_str()))
        }
        None if message.is_empty() => "Change something in the system?".into(),
        None => message.into(),
    }
}

/// Lets polkit's helper ask for the password, and answers it.
fn check(user: &str, cookie: &str, password: &str) -> Result<(), String> {
    let helper = HELPERS.iter().find(|h| std::path::Path::new(h).exists()).ok_or("The part that checks passwords is missing")?;
    let mut child = Command::new(helper)
        .arg(user)
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let (Some(mut to), Some(from)) = (child.stdin.take(), child.stdout.take()) else { return Err("That did not work".into()) };
    let mut say = |line: &str| to.write_all(format!("{line}\n").as_bytes()).and_then(|()| to.flush()).map_err(|e| e.to_string());
    say(cookie)?;
    let (mut good, mut why) = (false, String::new());
    for line in BufReader::new(from).lines().map_while(Result::ok) {
        if line.starts_with("PAM_PROMPT_ECHO_OFF") {
            say(password)?;
        } else if line.starts_with("PAM_PROMPT_ECHO_ON") {
            say("")?;
        } else if let Some(text) = line.strip_prefix("PAM_ERROR_MSG ") {
            why = text.into();
            say("")?;
        } else if line.starts_with("PAM_TEXT_INFO") {
            say("")?;
        } else if line.starts_with("SUCCESS") {
            good = true;
        }
    }
    let _ = child.wait();
    if good { Ok(()) } else { Err(if why.is_empty() { "That was not it. Once more?".into() } else { why }) }
}

/// What it wants, and the command it would run. Only the system writes this, so a program cannot pretend.
fn question(message: &str) -> (String, String) {
    let Some(run) = message.strip_prefix("Authentication is needed to run `").and_then(|m| m.strip_suffix("' as the super user")) else {
        return (sentence(message), String::new());
    };
    if run == "/usr/libexec/lwk-android" {
        return ("Get what Android apps need?".into(), String::new());
    }
    if run.starts_with("/usr/bin/apt-get install ") {
        return ("Install this for the whole PC?".into(), String::new());
    }
    ("Let this run with all rights?".into(), format!("{run}\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_what_would_run() {
        let ask = |what: &str| question(&format!("Authentication is needed to run `{what}' as the super user"));
        assert_eq!(ask("/usr/libexec/lwk-android").0, "Get what Android apps need?");
        assert_eq!(ask("/usr/bin/apt-get install -y -- /home/a/x.deb").0, "Install this for the whole PC?");
        assert_eq!(ask("/usr/bin/id -u"), ("Let this run with all rights?".into(), "/usr/bin/id -u\n".into()));
        assert_eq!(question("Authentication is required to mount Windows").0, "Mount Windows?");
    }

    #[test]
    fn short_questions() {
        assert_eq!(sentence("Authentication is required to mount Windows (/dev/sda3)"), "Mount Windows (/dev/sda3)?");
        assert_eq!(sentence("Authentication is needed to run `/usr/bin/id' as the super user"), "Run `/usr/bin/id' as the super user?");
        assert_eq!(sentence("Do it"), "Do it");
        assert_eq!(sentence("Authentication is required to "), "");
        assert!(!sentence("").is_empty());
    }
}
