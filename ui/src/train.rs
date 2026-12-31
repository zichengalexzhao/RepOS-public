use super::*;
fn slot(row: &V) -> &V {
    if row["substitutedForExerciseId"].is_number() {
        &row["substitutedForExerciseId"]
    } else {
        &row["exerciseId"]
    }
}
fn rest(item: &V) -> String {
    clock(item["restSeconds"].as_i64().unwrap_or(90))
}
impl App {
    fn current(&self) -> &V {
        self.session(self.date())
    }
    fn adjustment(&self, item: &V) -> &V {
        rows(&self.current()["overrides"])
            .iter()
            .find(|o| o["prescribedExerciseId"] == item["exerciseId"])
            .unwrap_or(&V::Null)
    }
    fn prescribed(&self, item: &V, key: &str) -> i64 {
        self.adjustment(item)[key]
            .as_i64()
            .unwrap_or_else(|| n(&item[key]))
    }
    pub fn goal(&self, item: &V) -> usize {
        self.prescribed(item, "targetSets") as usize
    }
    pub fn slot_sets(&self, item: &V) -> Vec<&V> {
        self.sets(&self.current()["id"])
            .into_iter()
            .filter(|r| *slot(r) == item["exerciseId"])
            .collect()
    }
    fn actual<'a>(&'a self, item: &'a V, i: usize) -> &'a V {
        let selected = &self.ui[format!("swap{i}")];
        if selected.is_number() {
            return selected;
        }
        let decision = self.adjustment(item);
        let sets = self.slot_sets(item);
        if decision["exerciseId"].is_number()
            && sets
                .iter()
                .all(|r| n(&r["id"]) <= n(&decision["afterSetId"]))
        {
            return &decision["exerciseId"];
        }
        sets.last()
            .map_or(&item["exerciseId"], |r| &r["exerciseId"])
    }
    fn history(&self, id: &V) -> Vec<&V> {
        let mut group = vec![];
        let mut latest = "";
        for session in self.list("sessions") {
            let date = s(&session["date"]);
            if date >= self.date() || date <= latest {
                continue;
            }
            let prior: Vec<_> = self
                .sets(&session["id"])
                .into_iter()
                .filter(|r| r["exerciseId"] == *id)
                .collect();
            if !prior.is_empty() {
                group = prior;
                latest = date
            }
        }
        group
    }
    pub(super) fn values(&self, item: &V, i: usize) -> (f64, i64) {
        let id = self.actual(item, i);
        let sets = self.slot_sets(item);
        let last = sets.iter().rev().find(|r| r["exerciseId"] == *id);
        let step = if self.unit() == "kg" { 2.5 } else { 5. };
        let history = self.history(id);
        let default = history.last().map_or_else(
            || {
                if item["exerciseId"] == *id {
                    f(&item["targetWeight"])
                } else {
                    0.
                }
            },
            |r| f(&r["weightKg"]),
        );
        let weight = last.map_or(default, |r| f(&r["weightKg"])) * self.factor();
        let mut weight = (weight / step).round() * step;
        let mut reps = last
            .copied()
            .or_else(|| history.last().copied())
            .map_or(self.prescribed(item, "targetRepsMax"), |r| n(&r["reps"]));
        if sets.is_empty()
            && weight > 0.
            && history.len() >= self.goal(item)
            && history
                .iter()
                .take(self.goal(item))
                .all(|r| n(&r["reps"]) >= self.prescribed(item, "targetRepsMax"))
        {
            weight += step;
            reps = self.prescribed(item, "targetRepsMin");
        }
        let decision = self.adjustment(item);
        if decision["exerciseId"] == *id {
            if decision["targetWeightKg"].is_number()
                && (*id != item["exerciseId"] || decision["targetWeightKg"] != item["targetWeight"])
                && sets
                    .iter()
                    .all(|r| n(&r["id"]) <= n(&decision["afterSetId"]))
            {
                weight = f(&decision["targetWeightKg"]) * self.factor();
            }
            let min = self.prescribed(item, "targetRepsMin");
            let max = self.prescribed(item, "targetRepsMax");
            if min <= max && (min != n(&item["targetRepsMin"]) || max != n(&item["targetRepsMax"]))
            {
                reps = reps.clamp(min, max);
            }
        }
        (
            self.ui[format!("weight{i}")]
                .as_f64()
                .unwrap_or((weight / step).round() * step),
            self.ui[format!("reps{i}")].as_i64().unwrap_or(reps),
        )
    }
    fn card(&self, item: &V, i: usize, focused: bool) -> (String, String) {
        let id = self.actual(item, i);
        let lift = val(&self.lift(id)["name"]);
        let prior = self.history(id);
        let goal = self.goal(item);
        let sets = self.slot_sets(item);
        let count = sets.len();
        let (weight, reps) = self.values(item, i);
        let unit = self.unit();
        let pr = self
            .list("sets")
            .iter()
            .filter(|r| r["exerciseId"] == *id && r["removed"] != true)
            .map(|r| f(&r["weightKg"]))
            .fold(0., f64::max);
        let history = prior.first().map_or(String::new(), |first| {
            format!(
                "Last · <!---->{} × {}",
                if first["weightKg"].is_null() {
                    "BW".into()
                } else {
                    format!("{} {unit}", self.load(&first["weightKg"]))
                },
                prior
                    .iter()
                    .map(|r| val(&r["reps"]))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        });
        let note = self
            .list("notes")
            .iter()
            .find(|r| r["exerciseId"] == *id && r["date"] == self.date())
            .map_or(String::new(), |r| val(&r["note"]));
        let undo = sets.last().map_or(String::new(), |row| {
            if self.current()["completedAt"].is_number(){String::new()}else{format!("<button class='btn-ghost tap-target -ml-2 h-9 px-2 text-meta' data-do='undo:{}'>Undo last set</button>",row["id"])}
        });
        let mut vars = fields! {"i":i,"id":id,"number":i+1,"goal":goal,"target":format!("{goal}<!----> × <!---->{}–{}",self.prescribed(item,"targetRepsMin"),self.prescribed(item,"targetRepsMax")),"lift":lift,"count":count,"rest":rest(item),"unit":unit,"history":history,"pr":if pr>0.{format!("PR <!---->{}<!----> <!---->{unit}",self.load(&json!(pr)))}else{String::new()},"weight":round(weight),"reps":reps,"note":note,"undo":undo,"caption":if note.is_empty(){"Add note"}else{&note}};
        let mut badges = String::new();
        let mut lines = String::new();
        for j in 0..goal.max(count) {
            let logged = sets.get(j);
            let active = focused && j == count;
            let style = if active {
                "border-dashed border-accent-line text-accent-ink"
            } else if logged.is_some() {
                "border-transparent bg-accent-soft text-accent-ink"
            } else {
                "border-line bg-inset text-ink-3"
            };
            let text = logged.map_or_else(
                || format!("Set <!---->{}", j + 1),
                |r| {
                    format!(
                        "✓ <!---->{}<!---->×<!---->{}",
                        self.load(&r["weightKg"]),
                        r["reps"]
                    )
                },
            );
            badges += &format!(
                "<div class='flex items-center gap-1 rounded-lg border px-2.5 py-1.5 font-display text-xs font-bold tabular-nums {style}'>{text}</div>"
            );
            vars.insert("num".into(), (j + 1).to_string());
            vars.insert(
                "last".into(),
                prior.get(j).map_or("-".into(), |r| {
                    format!(
                        "{}×{}",
                        if r["weightKg"].is_null() {
                            "–".into()
                        } else {
                            self.load(&r["weightKg"])
                        },
                        r["reps"]
                    )
                }),
            );
            vars.insert(
                "load".into(),
                format!(
                    "{} {unit}",
                    logged.map_or_else(|| round(weight), |r| self.load(&r["weightKg"]))
                ),
            );
            vars.insert(
                "reps".into(),
                logged.map_or(reps, |r| n(&r["reps"])).to_string(),
            );
            vars.insert(
                "state".into(),
                if logged.is_some() {
                    "✓"
                } else {
                    "<span class='text-sm text-ink-3'>-</span>"
                }
                .into(),
            );
            lines += &tpl(
                if logged.is_some() {
                    html!("logged-row")
                } else if active {
                    html!("active-row")
                } else {
                    html!("train-row")
                },
                &vars,
            )
        }
        vars.insert("num".into(), (count + 1).to_string());
        vars.insert("reps".into(), reps.to_string());
        vars.insert("badges".into(), badges);
        vars.insert("rows".into(), lines);
        let templates = if focused && count < goal {
            (html!("m-active"), html!("d-active"))
        } else {
            (html!("m-train"), html!("d-train"))
        };
        (tpl(templates.0, &vars), tpl(templates.1, &vars))
    }
    pub fn train(&self) -> String {
        let date = Date::parse(self.date()).unwrap();
        let day = self.day(self.date(), true);
        let sess = self.current().clone();
        let active =
            sess["completedAt"].is_null() && sess["routineDayId"] == day["id"] && !sess.is_null();
        let items = rows(&day["items"]);
        if items.is_empty() {
            return format!(
                "<main class='mx-auto p-6'><h1 class='font-display text-3xl font-black'>Rest day</h1>{}</main>",
                button("pick", "Train a different day")
            );
        }
        let sets = self.sets(&sess["id"]);
        let count = sets.len();
        let volume = sets
            .iter()
            .map(|r| f(&r["weightKg"]) * f(&r["reps"]))
            .sum::<f64>()
            * self.factor();
        let complete = sess["completedAt"].is_number();
        let focus = self.ui["focus"]
            .as_u64()
            .map(|i| i as usize)
            .unwrap_or_else(|| {
                items
                    .iter()
                    .position(|e| self.slot_sets(e).len() < self.goal(e))
                    .unwrap_or(0)
            });
        let mut mobile = String::new();
        let mut desktop = String::new();
        let mut total = 0;
        let mut groups = Vec::new();
        for (i, item) in items.iter().enumerate() {
            let (m, d) = self.card(item, i, active && !complete && focus == i);
            mobile += &m;
            desktop += &d;
            total += self.goal(item);
            let group = val(&self.lift(&item["exerciseId"])["muscleGroup"]);
            if !groups.contains(&group) {
                groups.push(group)
            }
        }
        let next = &items[(focus + usize::from(active && !complete)) % items.len()];
        let end = n(&self.env["rest"]);
        let running = active && end > n(&self.env["now"]);
        let seconds = if running {
            n(&self.env["seconds"]).max(1)
        } else {
            items[focus % items.len()]["restSeconds"]
                .as_i64()
                .unwrap_or(90)
        };
        let timer = if running {
            tpl(html!("timer"), &fields! {"end":end,"seconds":seconds})
        } else {
            String::new()
        };
        let controls = if running {
            "<div class='flex gap-2'><button class='btn-secondary flex-1 px-0 text-meta' data-do='short'>−15s</button><button class='btn-secondary flex-1 px-0 text-meta' data-do='long'>+15s</button><button class='btn-secondary flex-1 px-0 text-meta' data-do='skip'>Skip</button></div>"
        } else {
            "<div class='mt-1 text-center text-meta text-ink-3'>Log a set to auto-start your rest</div>"
        };
        // ReFit mounts the fixed sheet inside main, after both layouts.
        let swap = if self.panel == "swap" {
            self.picker()
        } else {
            String::new()
        };
        tpl(
            if complete {
                html!("complete")
            } else if active {
                html!("active")
            } else {
                html!("train")
            },
            &fields! {"swap":swap,"mobiletimer":timer,"spacer":if running{"h-36 max-[359px]:h-48"}else{"h-8"},"duration":clock(seconds),"clockdata":if running{format!("data-rest='{end}'")}else{String::new()},"timerstate":if running{"remaining"}else{"ready"},"controls":controls,"mpick":if count==0{html!("m-pick")}else{""},"dpick":if count==0{html!("d-pick")}else{""},"summary":format!("{count}<!----> of <!---->{total}<!----> sets logged<!----> · {} {} volume",volume.round()as i64,self.unit()),"date":format!("{} · {}",wd(&json!(date.wd())),date.short().to_uppercase()),"title":format!("{}<!----> Day",val(&day["label"])),"desc":format!("{} exercises · {}",items.len(),groups.join(" · ")),"mcards":mobile,"dcards":desktop,"start":sess["startedAt"],"progress":format!("{count}<!---->/<!---->{total}"),"sets":count,"total":total,"volume":volume.round() as i64,"reps":sets.iter().map(|r|n(&r["reps"])).sum::<i64>(),"pct":format!("{}%",count*100/total.max(1)),"next":val(&self.lift(&next["exerciseId"])["name"]),"nexttarget":format!("{} · rest {}",target(next),rest(next)),"unit":self.unit()},
        )
    }
    pub fn dialog(&self) -> String {
        let i = n(&self.ui["focus"]) as usize;
        let mut content = String::new();
        let title = match self.panel.as_str() {
            "conflict" => {
                content += &button("replace", "Unassign the other day");
                "Weekday already assigned"
            }
            "finish" => {
                content += &button("complete", "Finish?");
                "Finish session"
            }
            "undo" => {
                content += &button("delete", "Remove last set");
                "Undo last set"
            }
            "pick" => {
                for d in self.days() {
                    content += &format!(
                        "<a class='btn-secondary w-full my-1' href='/?day={}&amp;date={}'>{} · {}</a>",
                        d["id"],
                        self.date(),
                        val(&d["label"]),
                        wd(&d["weekday"])
                    )
                }
                if !self.current().is_null() {
                    content += &button("discard", "Clear")
                }
                "Train a different day"
            }
            "add" => return self.picker(),
            "custom" => {
                content +=
                    "<input class='field w-full' name='customName' placeholder='Exercise name'>";
                for (key, options) in [
                    ("muscleGroup", MUSCLES.as_slice()),
                    ("equipment", GEAR.as_slice()),
                ] {
                    content += &format!("<select class='field w-full my-2' name='{key}'>");
                    for option in &options[1..] {
                        content += &format!("<option value='{option}'>{}</option>", cap(option))
                    }
                    content += "</select>"
                }
                content += &button("create", "Create &amp; add");
                "Create custom exercise"
            }
            "note" => {
                let item = &self.day(self.date(), true)["items"][i];
                let id = self.actual(item, i);
                let note = self
                    .list("notes")
                    .iter()
                    .find(|r| r["exerciseId"] == *id && r["date"] == self.date())
                    .map_or(String::new(), |r| val(&r["note"]));
                content += &format!(
                    "<textarea class='field' data-blur='save-note:{id}' placeholder='How did it feel?'>{note}</textarea>"
                );
                "Note"
            }
            "chat" => {
                if self.data["coach"]["enabled"] == true {
                    if let Some(name) = self.data["coach"]["provider"].as_str() {
                        content += &format!(
                            "<p class='text-meta'>{} · Recovery sharing {}</p>",
                            esc(name),
                            if self.data["coach"]["shareRecovery"] == true {
                                "on"
                            } else {
                                "off"
                            }
                        );
                    }
                    for m in self
                        .list("messages")
                        .iter()
                        .filter(|m| m["date"] == self.date())
                    {
                        content += &format!("<p class='my-3'>{}</p>", val(&m["text"]));
                        for p in rows(&m["proposals"]) {
                            if p["change"].is_object() {
                                let change = &p["change"];
                                let mut details = vec![];
                                if change["exerciseId"].is_number() {
                                    details.push(format!(
                                        "Switch to {}",
                                        val(&self.lift(&change["exerciseId"])["name"])
                                    ))
                                }
                                if change["targetSets"].is_number() {
                                    details
                                        .push(format!("{} total sets", val(&change["targetSets"])))
                                }
                                for (key, label) in [
                                    ("targetRepsMin", "Minimum reps"),
                                    ("targetRepsMax", "Maximum reps"),
                                ] {
                                    if change[key].is_number() {
                                        details.push(format!("{label} {}", val(&change[key])))
                                    }
                                }
                                if let Some(kg) = change["targetWeightKg"].as_f64() {
                                    details.push(format!(
                                        "{} {}",
                                        round(kg * self.factor()),
                                        self.unit()
                                    ))
                                }
                                content += &format!(
                                    "<section class='rounded-xl border border-line bg-card p-3 my-2'><strong>{} · {}</strong><p class='text-sm text-ink-2 mt-1'>{}</p><p class='text-meta mt-1'>This workout only</p></section>",
                                    val(&p["prescribedName"]),
                                    details.join(" · "),
                                    val(&p["reason"])
                                );
                            }
                            if p["status"] == "pending" {
                                content += &button(
                                    &format!("apply:{}", p["id"]),
                                    &format!("Apply change to {}", val(&p["prescribedName"])),
                                );
                                content += &button(&format!("dismiss:{}", p["id"]), "Dismiss")
                            } else {
                                content += &format!(
                                    "<p role='status' class='text-meta font-bold'>{}</p>",
                                    esc(&cap(s(&p["status"])))
                                )
                            }
                        }
                    }
                    if self.data["coach"]["available"] == false {
                        content += "<a href='/settings/trainer'>Choose an AI app</a>"
                    } else {
                        content += "<input name='message' class='field w-full' placeholder='Ask about your workout' data-enter='send'>";
                        content += &button("send", "Send")
                    }
                } else {
                    content += if self.data["coach"]["available"] == false {
                        "<a href='/settings/trainer'>Choose an AI app</a>"
                    } else if self.data["coach"]["available"].is_boolean() {
                        "<a href='/settings'>Coach settings</a>"
                    } else {
                        "<a href='/settings'>Enable the local coach in Settings</a>"
                    }
                }
                "Coach"
            }
            _ => "",
        };
        let close = if self.panel == "chat" {
            "Close coach chat"
        } else {
            "Close"
        };
        format!(
            "<dialog class='m-auto rounded-card border border-line bg-card text-ink p-5' style='width:min(92vw,440px);max-height:80dvh'><h2 class='section-title'>{title}</h2>{content}{}</dialog>",
            button("close", close)
        )
    }
    pub fn workout(&mut self, cmd: &str, i: usize) -> V {
        let day = self.day(self.date(), true);
        let item = &day["items"][i];
        let sess = self.current().clone();
        let mut body =
            json!({"op":cmd,"date":self.date(),"routineDayId":day["id"],"sessionId":sess["id"]});
        match cmd {
            "focus" | "swap" | "note" => {
                self.ui["focus"] = json!(i);
                if cmd != "focus" {
                    self.panel = cmd.into()
                } else if sess["routineDayId"] != body["routineDayId"] {
                    body["op"] = json!("start");
                    return json!({"write":body});
                }
                return json!({});
            }
            "choose" => {
                let idx = n(&self.ui["focus"]);
                self.ui[format!("swap{idx}")] = json!(i);
                self.ui[format!("weight{idx}")] = V::Null;
                self.ui[format!("reps{idx}")] = V::Null;
                self.panel.clear();
                return json!({});
            }
            "minus" | "plus" | "less" | "more" => {
                let (w, r) = self.values(item, i);
                let step = if self.unit() == "lb" { 5. } else { 2.5 };
                if matches!(cmd, "plus" | "minus") {
                    self.ui[format!("weight{i}")] =
                        json!((w + if cmd == "plus" { step } else { -step }).max(0.))
                } else {
                    self.ui[format!("reps{i}")] =
                        json!((r + if cmd == "more" { 1 } else { -1 }).clamp(1, 1000))
                }
                let day = self.day(self.date(), true);
                let item = &day["items"][i];
                let (weight, reps) = self.values(item, i);
                let lift = s(&self.lift(self.actual(item, i))["name"]);
                let caption = format!("{} {} × {reps}", round(weight), self.unit());
                let num = self.slot_sets(item).len() + 1;
                return json!({"silent":true,"text":{
                   (format!("weight{i}")):round(weight),(format!("reps{i}")):reps,(format!("log{i}")):caption
                },"labels":{(format!("log{i}")):format!("Log {caption}, set {num} of {lift}")}});
            }
            "log" => {
                let (weight, reps) = self.values(item, i);
                let id = self.actual(item, i);
                body["exerciseId"] = id.clone();
                if id != &item["exerciseId"] {
                    body["substitutedForExerciseId"] = item["exerciseId"].clone()
                }
                body["weightKg"] = json!(weight / self.factor());
                body["reps"] = json!(reps);
                body["idempotencyKey"] = self.env["key"].clone();
                self.ui["focus"] = json!(i)
            }
            "save-note" => {
                body =
                    json!({"op":"note","date":self.date(),"exerciseId":i,"note":self.env["value"]})
            }
            "undo" => {
                self.panel = cmd.into();
                self.ui["remove"] = json!(i);
                return json!({});
            }
            "delete" => body = json!({"op":"undo","id":self.ui["remove"]}),
            "complete" => body["op"] = json!("finish"),
            "finish"
                if !self.sets(&sess["id"]).is_empty()
                    && self.sets(&sess["id"]).len()
                        < rows(&day["items"])
                            .iter()
                            .map(|e| self.goal(e))
                            .sum::<usize>() =>
            {
                self.panel = "finish".into();
                return json!({});
            }
            "pick" | "chat" => {
                self.panel = cmd.into();
                return json!({});
            }
            "send" => {
                body["op"] = json!("chat");
                body["message"] = self.env["fields"]["message"].clone()
            }
            "apply" | "dismiss" => body = json!({"op":"proposal","action":cmd,"id":i}),
            "skip" | "short" | "long" => {
                let rest = match cmd {
                    "short" => n(&self.env["rest"]) - 15000,
                    "long" => n(&self.env["rest"]) + 15000,
                    _ => 0,
                };
                self.env["rest"] = json!(rest);
                return json!({"rest":rest});
            }
            "resume" | "start" | "finish" | "discard" => {}
            _ => return json!({}),
        }
        json!({"write":body})
    }
}

const MUSCLES: [&str; 9] = [
    "all",
    "chest",
    "back",
    "shoulders",
    "legs",
    "arms",
    "core",
    "cardio",
    "full-body",
];
const GEAR: [&str; 8] = [
    "all",
    "machine",
    "dumbbell",
    "barbell",
    "cable",
    "bodyweight",
    "kettlebell",
    "other",
];
impl App {
    fn picker(&self) -> String {
        let mut opts = fields! {"title":if self.panel=="swap"{"Swap this lift"}else{"Add exercise"},"search":val(&self.env["fields"]["search"])};
        let mut list: Vec<_> = self.list("exercises").iter().collect();
        list.sort_by_key(|e| s(&e["name"]).to_lowercase());
        for (key, field, values) in [
            ("muscle", "muscleGroup", MUSCLES.as_slice()),
            ("gear", "equipment", GEAR.as_slice()),
        ] {
            let selected = n(&self.ui[key]) as usize;
            for (i, &value) in values.iter().enumerate() {
                opts.insert(format!("{key}{i}"), (i == selected).to_string());
                if i == selected && i != 0 {
                    list.retain(|e| e[field] == value)
                }
            }
        }
        let mut choices = String::new();
        for e in list {
            if self.panel == "add"
                && rows(&self.edit["items"])
                    .iter()
                    .any(|r| r["exerciseId"] == e["id"])
            {
                continue;
            }
            let initials = s(&e["name"])
                .split_whitespace()
                .take(2)
                .filter_map(|w| w.chars().next())
                .collect::<String>()
                .to_uppercase();
            choices += &tpl(
                html!("choice"),
                &fields! {"id":e["id"],"lift":val(&e["name"]),"initial":esc(&initials),"muscle":cap(&val(&e["muscleGroup"])),"equipment":cap(&val(&e["equipment"]))},
            );
        }
        choices += &button("custom", "+ Create custom exercise");
        opts.insert("choices".into(), choices);
        tpl(html!("picker"), &opts)
    }
}
