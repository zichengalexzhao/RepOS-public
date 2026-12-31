use super::*;
pub const DAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];
const MONTH: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Date(pub i32, pub usize, pub usize);
impl Date {
    pub fn parse(d: &str) -> Option<Self> {
        let mut it = d.split('-');
        let x = Self(
            it.next()?.parse().ok()?,
            it.next()?.parse().ok()?,
            it.next()?.parse().ok()?,
        );
        ((1900..=2200).contains(&x.0)
            && (1..=12).contains(&x.1)
            && (1..=x.len()).contains(&x.2)
            && x.iso() == d)
            .then_some(x)
    }
    pub fn iso(self) -> String {
        format!("{}-{:02}-{:02}", self.0, self.1, self.2)
    }
    pub fn short(self) -> String {
        format!("{} {}", &MONTH[self.1 - 1][..3], self.2)
    }
    fn len(self) -> usize {
        match self.1 {
            2 => 28 + usize::from(self.0 % 4 == 0 && (self.0 % 100 != 0 || self.0 % 400 == 0)),
            4 | 6 | 9 | 11 => 30,
            _ => 31,
        }
    }
    pub fn wd(self) -> usize {
        let y = self.0 - i32::from(self.1 < 3);
        ((y + y / 4 - y / 100
            + y / 400
            + [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4][self.1 - 1]
            + self.2 as i32)
            % 7) as usize
    }
    fn month(self, by: i32) -> Self {
        let m = self.1 as i32 + by - 1;
        Self(self.0 + m.div_euclid(12), m.rem_euclid(12) as usize + 1, 1)
    }
    pub fn shift(mut self, by: i32) -> Self {
        for _ in 0..by.unsigned_abs() {
            if by > 0 {
                self.2 += 1;
                if self.2 > self.len() {
                    self = self.month(1)
                }
            } else if self.2 == 1 {
                self = self.month(-1);
                self.2 = self.len()
            } else {
                self.2 -= 1
            }
        }
        self
    }
}
pub fn wd(d: &V) -> String {
    d.as_u64()
        .map_or("ANY DAY".into(), |i| DAYS[i as usize][..3].to_uppercase())
}
pub fn gear(e: &V) -> String {
    format!(
        "{} · {}",
        cap(&val(&e["muscleGroup"])),
        cap(&val(&e["equipment"]))
    )
}
pub fn target(item: &V) -> String {
    format!(
        "{} × {}–{}",
        item["targetSets"], item["targetRepsMin"], item["targetRepsMax"]
    )
}
impl App {
    pub fn real(&self, d: Date) -> bool {
        !self.sets(&self.session(&d.iso())["id"]).is_empty()
    }
    fn scheduled(&self, d: Date) -> &V {
        self.days()
            .find(|day| day["weekday"] == d.wd())
            .unwrap_or(&V::Null)
    }
    fn moved(&self, d: Date) -> bool {
        let day = self.scheduled(d);
        if day.is_null() {
            return false;
        }
        let start = d.shift(-(d.wd() as i32));
        (0..7).any(|i| {
            let date = start.shift(i);
            date != d && self.session(&date.iso())["routineDayId"] == day["id"] && self.real(date)
        })
    }
    fn oura_card(&self) -> String {
        let oura = &self.data["oura"];
        let Some(available) = oura["available"].as_bool() else {
            return html!("recovery-preview").into();
        };
        let connected = oura["connected"] == true;
        let (title, description) = match (available, connected) {
            (true, true) => (
                "Oura connected",
                "RepOS reads daily summaries only. Saved readings stay here if you disconnect.",
            ),
            (true, false) => (
                "Connect your Oura ring",
                "See sleep, readiness, HRV and resting heart rate alongside your training. RepOS only reads daily summaries.",
            ),
            (false, _) => (
                "Saved Oura readings",
                "Sync is unavailable. Missing values appear as a dash.",
            ),
        };
        let mut controls = String::new();
        if available {
            controls += if connected {
                r#"<button class="btn-primary" data-do="oura-sync">Update from Oura</button>"#
            } else {
                r#"<button class="btn-primary" data-do="oura-connect">Connect Oura</button>"#
            };
        }
        if connected {
            controls += r#"<button class="btn-secondary" data-do="oura-disconnect">Disconnect Oura</button>"#;
        }
        let status = if connected && available {
            " is-connected"
        } else {
            ""
        };
        format!(
            r#"<style>{}</style>
<section aria-labelledby="recovery-connect" class="oura-card rounded-card border border-line bg-card p-4{status}">
<div><h2 class="section-title" id="recovery-connect">{title}</h2>
<p class="text-sm text-ink-2">{description}</p></div>
<div class="oura-actions">{controls}</div>
</section>"#,
            include_str!("recovery.css")
        )
    }

    pub fn calendar(&self, recovery: bool) -> String {
        let today = Date::parse(self.today()).unwrap();
        let first = Date::parse(&format!("{}-01", s(&self.env["query"]["month"])))
            .unwrap_or(today.month(0));
        let next = first.month(1).iso()[..7].to_string();
        let mut vars = fields! {"month":format!("{} {}",MONTH[first.1-1],first.0),"prev":&first.month(-1).iso()[..7],"next":next};
        if recovery {
            for (key, m) in [("before", first.month(-1)), ("after", first.month(1))] {
                vars.insert(key.into(), format!("{} {}", MONTH[m.1 - 1], m.0));
            }
            let mut history = String::new();
            for r in self
                .list("recovery")
                .iter()
                .rev()
                .filter(|r| s(&r["day"]).starts_with(&first.iso()[..7]))
            {
                let Some(d) = Date::parse(s(&r["day"])) else {
                    continue;
                };
                let metric = |key: &str| {
                    if r[key].is_number() {
                        val(&r[key])
                    } else {
                        "-".into()
                    }
                };
                let mins = (n(&r["sleepSeconds"]) + 30) / 60;
                let steps = n(&r["steps"]);
                history += &tpl(
                    html!("reading"),
                    &fields! {"num":d.2,"weekday":&DAYS[d.wd()][..3],"0":format!("{}, {}",&DAYS[d.wd()][..3],d.short()),"1":metric("readinessScore"),"2":metric("sleepScore"),"3":if r["sleepSeconds"].is_number(){format!("{}h {:02}m",mins/60,mins%60)}else{"-".into()},"4":metric("hrv"),"5":metric("restingHeartRate"),"6":if steps<1000{metric("steps")}else{format!("{},{:03}",steps/1000,steps%1000)}},
                );
            }
            vars.insert("rows".into(), history);
            vars.insert("connection".into(), self.oura_card());
            let page = tpl(html!("recovery"), &vars);
            return if first < today.month(0) {
                page.replace(
                    r#"<span aria-disabled="true" aria-label="Next month,"#,
                    &format!(r#"<a href="/recovery?month={next}" aria-label="Next month,"#),
                )
                .replace("›</span></span>", "›</span></a>")
            } else {
                page
            };
        }
        let mut streak = 0;
        let offset = i32::from(!self.scheduled(today).is_null() && !self.real(today));
        for i in offset..offset + 400 {
            let d = today.shift(-i);
            if self.real(d) {
                streak += 1
            } else if !self.scheduled(d).is_null() && !self.moved(d) {
                break;
            }
        }
        vars.insert(
            "streak".into(),
            plural(streak, "day").replace(' ', "<!----> <!---->"),
        );
        let mut rest = Vec::new();
        for j in 0..7 {
            if !self.days().any(|d| d["weekday"] == j) {
                rest.push(wd(&json!(j)))
            }
        }
        vars.insert("rest".into(), rest.join(" · "));
        let start = today.shift(-(today.wd() as i32));
        for desktop in [false, true] {
            let p = if desktop { "d" } else { "m" };
            let mut month = String::new();
            let mut cells = String::new();
            for pos in 0..(first.wd() + first.len()).div_ceil(7) * 7 {
                if pos < first.wd() || pos >= first.wd() + first.len() {
                    cells += if desktop {
                        html!("d-empty")
                    } else {
                        html!("m-empty")
                    }
                } else {
                    let d = first.shift((pos - first.wd()) as i32);
                    let date = d.iso();
                    let done = self.real(d);
                    let day = if done {
                        self.day(&date, false)
                    } else {
                        self.scheduled(d)
                    };
                    let template = match (desktop, done, d == today, day.is_null()) {
                        (true, true, ..) => html!("d-done"),
                        (false, true, ..) => html!("m-done"),
                        (true, _, true, _) => html!("d-today"),
                        (false, _, true, _) => html!("m-today"),
                        (true, _, _, true) => html!("d-rest"),
                        (false, _, _, true) => html!("m-rest"),
                        (true, ..) => html!("d-planned"),
                        _ => html!("m-planned"),
                    };
                    let label = if day.is_null() {
                        if desktop { "Rest".into() } else { "·".into() }
                    } else {
                        val(&day["label"])
                    };
                    let mut cell = template.to_string();
                    if d == today && done {
                        cell = cell
                            .replace(
                                "border border-line bg-card hover:border-line-strong",
                                "border-[1.5px] border-accent-line bg-accent-soft",
                            )
                            .replace(
                                "border border-line bg-card",
                                "border-[1.5px] border-accent-line bg-accent-soft",
                            )
                            .replace("tabular-nums text-ink\"", "tabular-nums text-accent-ink\"");
                    }
                    let status = if done {
                        ", done"
                    } else if day.is_null() {
                        ""
                    } else if d < today {
                        ", not trained"
                    } else {
                        ", planned"
                    };
                    let aria = format!(
                        "{}, {} {}{} - {}{}",
                        DAYS[d.wd()],
                        MONTH[d.1 - 1],
                        d.2,
                        if d == today { ", today" } else { "" },
                        if day.is_null() { "Rest day" } else { &label },
                        status
                    );
                    cells += &tpl(
                        &cell,
                        &fields! {"date":date,"num":d.2,"label":label,"aria":aria},
                    )
                }
                if pos % 7 == 6 {
                    month += &tpl(
                        if desktop {
                            html!("d-week")
                        } else {
                            html!("m-week")
                        },
                        &fields! {"cells":cells},
                    );
                    cells.clear()
                }
            }
            vars.insert(format!("{p}calendar"), month);
            let mut edits = String::new();
            for day in self.days() {
                edits += &tpl(
                    if desktop {
                        html!("d-edit")
                    } else {
                        html!("m-edit")
                    },
                    &fields! {"label":val(&day["label"]),"id":day["id"],"weekday":wd(&day["weekday"])},
                )
            }
            vars.insert(format!("{p}edits"), edits);
            let mut bars = String::new();
            let mut count = 0;
            let mut total = 0;
            for i in 0..7 {
                let d = start.shift(i);
                let day = self.scheduled(d);
                let real = self.real(d);
                let scheduled = !day.is_null();
                let performed =
                    real && (!scheduled || self.session(&d.iso())["routineDayId"] == day["id"]);
                let moved = scheduled && !performed && self.moved(d);
                total += usize::from(scheduled);
                count += usize::from(scheduled && (performed || moved));
                let (color, height, missed) = if performed {
                    ("bg-accent-mark", [34, 58], false)
                } else if moved {
                    (
                        "hatch border-[1.5px] border-dashed border-accent-line",
                        [34, 58],
                        false,
                    )
                } else if !scheduled {
                    ("bg-chart-muted", [6, 8], false)
                } else if d == today {
                    (
                        "bg-accent-soft border-[1.5px] border-solid border-accent-line",
                        [40, 64],
                        false,
                    )
                } else if d < today {
                    (
                        "bg-danger-soft border-[1.5px] border-solid border-danger-line",
                        [22, 32],
                        true,
                    )
                } else {
                    ("bg-chart-muted", [28, 44], false)
                };
                let cross = if missed {
                    let size = if desktop { 10 } else { 9 };
                    format!(
                        "<svg width='{size}' height='{size}' viewBox='0 0 10 10' aria-hidden='true' class='text-danger'><path d='M2 2l6 6M8 2L2 8' stroke='currentColor' stroke-width='1.8' stroke-linecap='round'/></svg>"
                    )
                } else {
                    String::new()
                };
                bars += &tpl(
                    if desktop {
                        html!("d-bar-planned")
                    } else {
                        html!("m-bar-planned")
                    },
                    &fields! {"letter":&DAYS[d.wd()][..1],"height":height[usize::from(desktop)],"fill":color,"cross":cross},
                )
            }
            vars.insert(format!("{p}bars"), bars);
            vars.insert(
                "done".into(),
                format!("{count}<!----> of <!---->{}<!----> done", total),
            );
        }
        tpl(html!("plan"), &vars)
    }
    pub fn details(&self) -> String {
        let Some(d) = Date::parse(self.path().rsplit('/').next().unwrap()) else {
            return "Invalid date".into();
        };
        let date = d.iso();
        let day = self.day(&date, false);
        let mut items = String::new();
        for item in rows(&day["items"]) {
            let e = self.lift(&item["exerciseId"]);
            items += &tpl(
                html!("planned"),
                &fields! {"lift":val(&e["name"]),"gear":gear(e),"target":target(item),"weight":if item["targetWeight"].is_null(){"by feel".to_string()}else{format!("{} {}",self.load(&item["targetWeight"]),self.unit())}},
            );
        }
        let sess = self.session(&date);
        let mut action = String::new();
        let real = self.real(d);
        if date == self.today() && !day.is_null() {
            action += &format!(
                "<a class='btn-primary mt-5 w-full' href='/'>{}</a>",
                if sess.is_null() {
                    "Start training"
                } else {
                    "Continue training"
                }
            );
        }
        if real {
            let mut grouped: BTreeMap<(i64, i64), String> = BTreeMap::new();
            for row in self.sets(&sess["id"]) {
                let k = (n(&row["exerciseId"]), n(&row["substitutedForExerciseId"]));
                let load = if row["weightKg"].is_null() {
                    "BW".into()
                } else {
                    format!("{} {}", self.load(&row["weightKg"]), self.unit())
                };
                grouped.entry(k).or_default().push_str(&format!("<span class='rounded-lg bg-inset px-2.5 py-1 text-xs tabular-nums text-ink-2'>{load} × {}</span>",row["reps"]));
            }
            let mut sets = String::new();
            for ((id, sub), badges) in grouped {
                let name = val(&self.lift(&json!(id))["name"]);
                let explanation = if sub == 0 {
                    String::new()
                } else {
                    format!(
                        "<div class='mt-0.5 text-meta font-semibold text-ink-3'>Instead of {}</div>",
                        val(&self.lift(&json!(sub))["name"])
                    )
                };
                sets += &format!(
                    "<div class='rounded-card border border-line bg-card p-4'><div class='font-display text-sm font-bold'>{name}</div>{explanation}<div class='mt-2 flex flex-wrap gap-1.5'>{badges}</div></div>"
                )
            }
            action += &tpl(
                html!("recorded"),
                &fields! {"sets":sets,"status":if sess["completedAt"].is_number(){"<span class='label text-accent-ink'>✓ Completed</span>"}else{""}},
            );
        }
        if day.is_null() {
            items="<div class='rounded-card border border-line bg-card p-6 text-center'><div class='font-display text-lg font-extrabold text-ink-2'>Rest day</div><div class='mt-1 text-sm text-ink-3'>No training scheduled.</div></div>".into()
        }
        tpl(
            html!("day"),
            &fields! {"date":format!("{}, {}",d.short(),d.0),"weekday":DAYS[d.wd()],"when":if date==self.today(){"Today"}else if date.as_str()<self.today(){"Past"}else{"Upcoming"},"planned":if real{"Was planned"}else{"Planned"},"action":action,"items":items,"label":if day.is_null(){"Rest".into()}else{val(&day["label"])}},
        )
    }
}
