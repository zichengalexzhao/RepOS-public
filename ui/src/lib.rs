// All screen rendering and transitions run in the browser in Rust.
use serde_json::{Value as V, json};
use std::{cell::RefCell, collections::BTreeMap};
type Fields = BTreeMap<String, String>;
fn s(x: &V) -> &str {
    x.as_str().unwrap_or_default()
}
fn n(x: &V) -> i64 {
    x.as_i64().unwrap_or_else(|| f(x) as i64)
}
fn f(x: &V) -> f64 {
    x.as_f64().unwrap_or_default()
}
fn rows(x: &V) -> &[V] {
    x.as_array().map(Vec::as_slice).unwrap_or_default()
}
fn esc(x: &str) -> String {
    x.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
fn val(x: &V) -> String {
    match x {
        V::Null => String::new(),
        V::String(v) => esc(v),
        V::Number(_) => f(x).to_string(),
        _ => x.to_string(),
    }
}
fn cap(x: &str) -> String {
    let mut c = x.chars();
    c.next()
        .map_or(String::new(), |a| a.to_uppercase().to_string() + c.as_str())
}
fn clock(sec: i64) -> String {
    format!("{}:{:02}", sec / 60, sec % 60)
}
fn round(v: f64) -> String {
    ((v * 10.).round() / 10.).to_string()
}
fn plural(v: usize, w: &str) -> String {
    format!("{v} {w}{}", if v == 1 { "" } else { "s" })
}
fn button(cmd: &str, label: &str) -> String {
    format!(r#"<button class="btn-secondary w-full my-1 px-4" data-do="{cmd}">{label}</button>"#)
}
// Single-pass interpolation prevents braces in athlete text becoming instructions.
fn tpl(src: &str, vars: &Fields) -> String {
    let mut out = String::with_capacity(src.len());
    let mut tail = src;
    while let Some((prefix, rest)) = tail.split_once('{') {
        out += prefix;
        let (key, after) = rest.split_once('}').unwrap();
        if let Some(v) = vars.get(key) {
            out += v
        }
        tail = after;
    }
    out + tail
}
macro_rules! html {
    ($name:literal) => {
        include_str!(concat!("../templates/", $name, ".html"))
    };
}
macro_rules! fields {($($k:literal:$v:expr),* $(,)?)=>{Fields::from([$(($k.to_string(),($v).to_string())),*])}}
mod ai;
mod calendar;
mod coach;
mod forms;
mod progress;
mod train;
use calendar::*;
#[derive(Default)]
struct App {
    data: V,
    env: V,
    ui: V,
    edit: V,
    panel: String,
    message: String,
}
impl App {
    fn path(&self) -> &str {
        s(&self.env["path"])
    }
    fn today(&self) -> &str {
        s(&self.env["today"])
    }
    fn date(&self) -> &str {
        let d = s(&self.env["query"]["date"]);
        if Date::parse(d).is_some() {
            d
        } else {
            self.today()
        }
    }
    fn unit(&self) -> &str {
        s(&self.data["profile"]["units"])
    }
    fn factor(&self) -> f64 {
        if self.unit() == "lb" {
            1. / 0.45359237
        } else {
            1.
        }
    }
    fn load(&self, x: &V) -> String {
        let step = if self.unit() == "lb" { 1. } else { 0.5 };
        ((f(x) * self.factor() / step).round() * step).to_string()
    }
    fn list(&self, key: &str) -> &[V] {
        rows(&self.data[key])
    }
    fn days(&self) -> impl Iterator<Item = &V> {
        self.list("days")
            .iter()
            .filter(|d| d["programId"] == self.data["program"]["id"])
    }
    fn find(&self, key: &str, id: &V) -> &V {
        self.list(key)
            .iter()
            .find(|r| r["id"] == *id)
            .unwrap_or(&V::Null)
    }
    fn lift(&self, id: &V) -> &V {
        self.find("exercises", id)
    }
    fn session(&self, date: &str) -> &V {
        self.list("sessions")
            .iter()
            .find(|r| r["date"] == date)
            .unwrap_or(&V::Null)
    }
    fn sets(&self, id: &V) -> Vec<&V> {
        self.list("sets")
            .iter()
            .filter(|r| r["sessionId"] == *id && r["removed"] != true)
            .collect()
    }
    fn day(&self, date: &str, pick: bool) -> &V {
        let sess = self.session(date);
        let id = s(&self.env["query"]["day"]).parse::<i64>().ok();
        if pick
            && self.sets(&sess["id"]).is_empty()
            && let Some(d) = self.days().find(|d| d["id"].as_i64() == id)
        {
            return d;
        }
        if !sess.is_null() {
            return self.find("days", &sess["routineDayId"]);
        }
        let wd = Date::parse(date).unwrap().wd();
        self.days().find(|d| d["weekday"] == wd).unwrap_or(&V::Null)
    }
    fn view(&self) -> String {
        let path = self.path();
        let session = self.session(self.date());
        let active = !session.is_null() && session["completedAt"].is_null();
        let (shell, page) = match path {
            "/login" => return html!("login").into(),
            "/plan" => (html!("shell-plan"), self.calendar(false)),
            "/recovery" => (html!("shell-recovery"), self.calendar(true)),
            "/progress" => (html!("shell-progress"), self.progress()),
            "/coach" => (html!("shell-coach"), self.coach()),
            "/coach/setup" | "/coach/equipment" => (html!("shell-coach"), self.form()),
            "/settings" | "/settings/trainer" => (html!("shell-settings"), self.form()),
            p if p.starts_with("/plan/day/") => (html!("shell-plan"), self.details()),
            p if p.starts_with("/plan/edit/") => (html!("shell-plan"), self.editor()),
            _ => (
                if active {
                    html!("shell-active")
                } else {
                    html!("shell-train")
                },
                self.train(),
            ),
        };
        let d = self.day(self.today(), false);
        let name = s(&self.data["profile"]["name"]);
        let vars = fields! {"name":esc(name),"initial":esc(&name.chars().take(1).collect::<String>().to_uppercase()),
        "today":if d.is_null(){"Rest day".into()}else{format!("{} Day",val(&d["label"]))},
        "count":if d.is_null(){"Recover &amp; refuel".into()}else{format!("{} planned",plural(rows(&d["items"]).len(),"exercise"))},
        "body":page};
        let mut result = tpl(shell, &vars);
        if self.path() == "/coach" {
            result.push_str(concat!("<style>", include_str!("coach.css"), "</style>"));
        }
        if matches!(self.path(), "/settings" | "/settings/trainer")
            && self.data["coach"]["available"].is_boolean()
        {
            result.push_str(concat!("<style>", include_str!("settings.css"), "</style>"));
        }
        if !self.panel.is_empty() && self.panel != "swap" {
            result += &self.dialog()
        }
        if !self.message.is_empty() {
            result += &format!(
                r#"<button style="position:fixed;bottom:96px;left:50%;transform:translateX(-50%);z-index:50" class="rounded-xl bg-card border border-line p-4" role="status" data-do="close">{}</button>"#,
                esc(&self.message)
            )
        }
        result
    }
    fn run(&mut self, mut input: V) -> V {
        if input["data"].is_object() {
            self.data = input["data"].take()
        }
        self.env = input;
        if self.edit.is_null() && self.path().starts_with("/plan/edit/") {
            self.init_edit()
        }
        let action = s(&self.env["event"]).to_string();
        let (cmd, arg) = action.split_once(':').unwrap_or((&action, ""));
        let i = arg.parse::<usize>().unwrap_or_default();
        self.message.clear();
        let mut out = match cmd {
            "" => json!({}),
            "close" => {
                self.panel.clear();
                json!({})
            }
            "expired" => {
                self.message = "REST DONE - GO".into();
                json!({})
            }
            "response" => self.response(),
            "muscle" | "gear" => {
                self.ui[cmd] = json!(i);
                json!({})
            }
            "custom" => {
                self.panel = "custom".into();
                json!({})
            }
            "create" => {
                let f = &self.env["fields"];
                json!({"write":{"op":"exercise","name":f["customName"],"equipment":f["equipment"],"muscleGroup":f["muscleGroup"]}})
            }
            "dark" | "light" | "system" => {
                self.env["theme"] = json!(cmd);
                json!({"theme":cmd})
            }
            "login" => json!({"signed":true,"go":"/"}),
            "logout" => json!({"signed":false,"go":"/login"}),
            _ if self.path() == "/" => self.workout(cmd, i),
            _ => self.action(cmd, i),
        };
        if matches!(
            out["write"]["op"].as_str(),
            Some("ai-link" | "ai-model" | "ai-remove" | "chat" | "coach")
        ) && self.data["coach"]["available"].is_boolean()
        {
            out["write"]["generation"] = self.data["coach"]["generation"].clone();
        }
        if out["write"].is_null() && out["go"].is_null() && out["silent"] != true {
            out["html"] = json!(self.view())
        }
        out
    }
}
thread_local! {
 static APP:RefCell<App>=RefCell::new(App::default());
 static IO:RefCell<Vec<u8>>=const{RefCell::new(Vec::new())};
}
#[unsafe(no_mangle)]
pub extern "C" fn reserve(len: usize) -> *mut u8 {
    IO.with_borrow_mut(|bytes| {
        bytes.resize(len, 0);
        bytes.as_mut_ptr()
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn dispatch() -> usize {
    IO.with_borrow_mut(|bytes| {
        let input = serde_json::from_slice(bytes).unwrap();
        let out = APP.with_borrow_mut(|a| a.run(input));
        *bytes = serde_json::to_vec(&out).unwrap();
        bytes.len()
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn output() -> *const u8 {
    IO.with_borrow(|bytes| bytes.as_ptr())
}
#[unsafe(no_mangle)]
pub extern "C" fn elapsed(ms: i64) -> i32 {
    (ms.max(0) / 1000) as i32
}

#[cfg(test)]
mod tests;
