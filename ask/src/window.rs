//! The window with the question. It ends with 0 only if polkit's helper said yes.

use futures_channel::oneshot;
use gtk::gdk::keys::constants::Escape;
use gtk::prelude::*;
use gtk::{Align, Orientation, glib};
use gtk_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use serde_json::Value;
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Command, Stdio, exit};
use std::thread;

const HELPERS: [&str; 2] = ["/usr/lib/polkit-1/polkit-agent-helper-1", "/usr/libexec/polkit-agent-helper-1"];

const LOOK: &str = "
window { background: rgba(5, 4, 3, .62); }
.card { background: #151311; border: 1px solid #3a3226; border-radius: 22px; padding: 28px 30px 22px; box-shadow: 0 24px 60px rgba(0, 0, 0, .6); }
.card * { font-family: 'IBM Plex Sans'; color: #f2eee6; }
.moon { background: #0b0a09; border-radius: 99px; min-width: 52px; min-height: 52px; box-shadow: 0 0 0 2px #f4c877, 0 0 22px 3px rgba(233, 162, 61, .45); margin-bottom: 20px; }
.what { font-size: 17px; font-weight: 600; }
.who, .hint { color: #9c9ca3; font-size: 13px; }
.hint.bad { color: #f4c877; }
entry { background: #0b0a09; border: 1px solid #3a3226; border-radius: 12px; padding: 9px 14px; box-shadow: none; caret-color: #e9a23d; font-size: 15px; }
entry:focus { border-color: #e9a23d; }
entry selection { background: #e9a23d; color: #0b0a09; }
button { background: #1f1c18; border: 1px solid #3a3226; border-radius: 12px; padding: 8px 20px; box-shadow: none; text-shadow: none; }
button:hover { background: #2a251f; }
button:focus { border-color: #e9a23d; }
button.yes { background: #e9a23d; border-color: #e9a23d; }
button.yes * { color: #0b0a09; font-weight: 600; }
button.yes:hover { background: #f4c877; }
button:disabled { opacity: .5; }
";

pub fn run() -> ! {
    let mut text = String::new();
    let read = std::io::stdin().read_to_string(&mut text);
    let words: Value = serde_json::from_str(&text).unwrap_or_default();
    if read.is_err() || words["cookie"].as_str().is_none() || gtk::init().is_err() {
        exit(2);
    }
    let word = |key: &str| words[key].as_str().unwrap_or("").to_string();
    let (user, cookie) = (word("user"), word("cookie"));

    let css = gtk::CssProvider::new();
    if let (Ok(()), Some(screen)) = (css.load_from_data(LOOK.as_bytes()), gtk::gdk::Screen::default()) {
        gtk::StyleContext::add_provider_for_screen(&screen, &css, gtk::STYLE_PROVIDER_PRIORITY_USER);
    }
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_title("LwkAsk");
    window.set_app_paintable(false);
    if let Some(visual) = gtk::prelude::GtkWindowExt::screen(&window).and_then(|s| s.rgba_visual()) {
        window.set_visual(Some(&visual));
    }
    window.init_layer_shell();
    window.set_namespace("lwkask");
    window.set_layer(Layer::Overlay);
    window.set_keyboard_mode(KeyboardMode::Exclusive);
    window.set_exclusive_zone(-1);
    for edge in [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom] {
        window.set_anchor(edge, true);
    }

    let card = gtk::Box::new(Orientation::Vertical, 10);
    card.style_context().add_class("card");
    card.set_halign(Align::Center);
    card.set_valign(Align::Center);
    card.set_size_request(400, -1);
    let moon = gtk::Box::new(Orientation::Vertical, 0);
    moon.style_context().add_class("moon");
    moon.set_halign(Align::Center);
    let what = label(&sentence(&word("message")), "what");
    let who = match word("app") {
        app if app.is_empty() => format!("With the password of {user}"),
        app => format!("{app} asks, and it takes the password of {user}"),
    };
    let who = label(&who, "who");
    let field = gtk::Entry::new();
    field.set_visibility(false);
    field.set_input_purpose(gtk::InputPurpose::Password);
    field.set_placeholder_text(Some("Password"));
    field.set_margin_top(8);
    let live = std::path::Path::new("/run/live").exists();
    let hint = label(if live { "On a stick the password is: live" } else { " " }, "hint");
    let no = gtk::Button::with_label("Not now");
    let yes = gtk::Button::with_label("Allow");
    yes.style_context().add_class("yes");
    let row = gtk::Box::new(Orientation::Horizontal, 10);
    row.set_halign(Align::Center);
    row.set_margin_top(6);
    row.add(&no);
    row.add(&yes);
    card.add(&moon);
    for part in [&what, &who] {
        card.add(part);
    }
    card.add(&field);
    card.add(&hint);
    card.add(&row);
    window.add(&card);

    no.connect_clicked(|_| exit(1));
    window.connect_key_press_event(|_, key| {
        if key.keyval() == Escape {
            exit(1);
        }
        glib::Propagation::Proceed
    });
    window.connect_delete_event(|_, _| exit(1));
    let send = {
        let (field, yes, hint) = (field.clone(), yes.clone(), hint.clone());
        move || {
            if field.text().is_empty() || !field.is_sensitive() {
                return;
            }
            let (password, user, cookie) = (field.text().to_string(), user.clone(), cookie.clone());
            field.set_sensitive(false);
            yes.set_sensitive(false);
            hint.set_text("Checking");
            hint.style_context().remove_class("bad");
            let (done, answer) = oneshot::channel();
            thread::spawn(move || done.send(check(&user, &cookie, &password)));
            let (field, yes, hint) = (field.clone(), yes.clone(), hint.clone());
            glib::MainContext::default().spawn_local(async move {
                let why = match answer.await {
                    Ok(Ok(())) => exit(0),
                    Ok(Err(why)) => why,
                    Err(_) => "That did not work".into(),
                };
                hint.set_text(&why);
                hint.style_context().add_class("bad");
                field.set_text("");
                field.set_sensitive(true);
                yes.set_sensitive(true);
                field.grab_focus();
            });
        }
    };
    let also = send.clone();
    field.connect_activate(move |_| also());
    yes.connect_clicked(move |_| send());
    window.show_all();
    field.grab_focus();
    gtk::main();
    exit(1)
}

fn label(text: &str, kind: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(text));
    l.style_context().add_class(kind);
    l.set_line_wrap(true);
    l.set_max_width_chars(44);
    l.set_justify(gtk::Justification::Center);
    l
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_questions() {
        assert_eq!(sentence("Authentication is required to mount Windows (/dev/sda3)"), "Mount Windows (/dev/sda3)?");
        assert_eq!(sentence("Authentication is needed to run `/usr/bin/id' as the super user"), "Run `/usr/bin/id' as the super user?");
        assert_eq!(sentence("Do it"), "Do it");
        assert_eq!(sentence("Authentication is required to "), "");
        assert!(!sentence("").is_empty());
    }
}
