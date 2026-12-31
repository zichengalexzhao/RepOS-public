use super::*;
use coach::{catalog, equipped};
impl App {
    pub fn form(&self) -> String {
        let p = &self.data["profile"];
        let mut vars = fields! {"name":val(&p["name"]),"initial":esc(&s(&p["name"]).chars().take(1).collect::<String>().to_uppercase()),"unit":self.unit()};
        match self.path() {
            "/coach/setup" => {
                for (k, v) in p.as_object().unwrap() {
                    if matches!(
                        k.as_str(),
                        "goal" | "experience" | "daysPerWeek" | "sessionMinutes" | "sex" | "units"
                    ) {
                        vars.insert(format!("{k}{}", val(v)), "selected".into());
                    } else {
                        vars.insert(k.clone(), val(v));
                    }
                }
                if p["bodyweightKg"].is_number() {
                    vars.insert(
                        "bodyweight".into(),
                        round(f(&p["bodyweightKg"]) * self.factor()),
                    );
                }
                tpl(html!("setup"), &vars)
            }
            "/coach/equipment" => {
                let lib = catalog();
                let presets = rows(&lib["presets"]);
                for preset in presets {
                    if equipped(&self.data, preset) {
                        vars.insert(val(&preset["id"]), "checked".into());
                    }
                }
                let custom = self
                    .list("equipment")
                    .iter()
                    .filter(|e| {
                        e["category"] == "other" && !presets.iter().any(|r| r["name"] == e["name"])
                    })
                    .map(|e| val(&e["name"]))
                    .collect::<Vec<_>>()
                    .join("\n");
                vars.insert("custom".into(), custom);
                tpl(html!("equipment"), &vars)
            }
            "/settings/trainer" if self.data["coach"]["available"].is_boolean() => self.ai(),
            "/settings/trainer" => {
                let mut cards = String::new();
                for r in self.list("connections") {
                    if !r["revokedAt"].is_null() {
                        continue;
                    }
                    let cmd = if self.ui["confirm"] == r["id"] {
                        "Confirm"
                    } else {
                        "Remove"
                    };
                    let control = button(&format!("revoke:{}", r["id"]), cmd);
                    cards += &format!("<div class='p-2'>{} {control}</div>", val(&r["name"]))
                }
                vars.insert(
                    "connections".into(),
                    if cards.is_empty() {
                        "No connections yet. Create one above.".into()
                    } else {
                        cards
                    },
                );
                tpl(html!("trainer"), &vars)
            }
            _ => {
                let enabled = self.data["coach"]["enabled"] == true;
                for (i, on) in [
                    self.unit() == "lb",
                    self.unit() == "kg",
                    self.env["theme"] == "dark",
                    self.env["theme"] == "light",
                    self.env["theme"] == "system",
                    enabled,
                    self.data["coach"]["shareRecovery"] == true,
                ]
                .iter()
                .enumerate()
                {
                    vars.insert(format!("b{i}"), on.to_string());
                    if i >= 5 {
                        vars.insert(format!("switch{i}"),format!("group relative h-[30px] w-[52px] flex-shrink-0 rounded-full border transition-colors disabled:border-line disabled:bg-raised {}",if *on{"bg-accent-mark border-accent-line"}else{"border-line-strong bg-inset"}));
                        vars.insert(format!("knob{i}"),format!("absolute top-[3px] h-[22px] w-[22px] rounded-full transition-[left] group-disabled:bg-ink-disabled {}",if *on{"left-[25px] bg-card"}else{"left-[3px] bg-ink-3"}));
                    }
                }
                vars.insert(
                    "status".into(),
                    if enabled {
                        "On - local demo only."
                    } else {
                        "Off - nothing is sent."
                    }
                    .into(),
                );
                let mut template = html!("settings").to_owned();
                if let Some(available) = self.data["coach"]["available"].as_bool() {
                    vars.insert(
                        "status".into(),
                        if !available {
                            "Choose a provider in AI apps."
                        } else if enabled {
                            "On - changes require approval."
                        } else {
                            "Off - nothing is sent."
                        }
                        .into(),
                    );
                    template=template.replace(r#"class="mx-auto h-full w-full max-w-lg overflow-y-auto px-5" style="padding-top: calc(env(safe-area-inset-top) + 24px);""#,r#"class="preferences overflow-y-auto""#)
                    .replace(r#"class="mt-7"><h2 class="section-title">Units"#,r#"class="mt-7 pref-card"><h2 class="section-title">Units"#)
                    .replace(r#"class="mt-7"><h2 class="section-title">Appearance"#,r#"class="mt-7 pref-card"><h2 class="section-title">Appearance"#)
                    .replace(r#"class="mt-8"><h2 class="section-title">Coach (AI)"#,r#"class="mt-8 pref-coach"><h2 class="section-title">Coach (AI)"#)
                    .replace("mt-8 pb-8","mt-8 pb-8 pref-account")
                    .replace("System follows your phone.","System follows your device.");
                    template=template.replace("Local demo coach. Ask for a session summary or a shorter workout. Replies use fixed rules.","Ask about the sets you logged on a selected day. Each question stands alone.")
.replace("Nothing leaves this Mac. Only use synthetic data.","Your question, up to 60 logged sets and active exercise names, units and targets, plus daily recovery readings if you enable sharing.")
.replace("only suggest. Nothing in your workout changes until you tap Apply.","suggest sets, reps, weight or an exercise swap for this workout. Tap Apply to accept.")
.replace("Sign out of this tab’s synthetic preview.","Sign out of this session.");
                    template = template.replace("Connected AI apps", "AI apps").replace(
                        "Let an AI app you use read your training and suggest changes.",
                        "ChatGPT, Claude, Gemini and Grok.",
                    );
                    if self.data["coach"]["provider"] == "ChatGPT" {
                        template = template.replace(
                            "No external AI provider is connected.",
                            "OpenAI, using your ChatGPT plan.",
                        );
                    } else if available {
                        template = template.replace(
                            "No external AI provider is connected.",
                            &format!(
                                "{}. API charges apply.",
                                val(&self.data["coach"]["provider"])
                            ),
                        );
                    } else if !enabled {
                        template = template.replace("data-do=\"coach-toggle\"", "disabled");
                    }
                }
                tpl(&template, &vars).replace(
                    "data-do=\"share\"",
                    if enabled {
                        "data-do=\"share\""
                    } else {
                        "data-do=\"share\" disabled"
                    },
                )
            }
        }
    }
    pub fn init_edit(&mut self) {
        let id = self.path().rsplit('/').next().unwrap().parse::<u64>().ok();
        let Some(d) = self.days().find(|d| d["id"].as_u64() == id).cloned() else {
            return;
        };
        let items:Vec<_>=rows(&d["items"]).iter().map(|v|json!({"exerciseId":v["exerciseId"],"sets":v["targetSets"],"repMin":v["targetRepsMin"],"repMax":v["targetRepsMax"],"weightKg":v["targetWeight"],"rest":v["restSeconds"],"notes":v["notes"]})).collect();
        self.edit = json!({"op":"edit","dayId":d["id"],"version":d["version"],"weekday":d["weekday"],"label":d["label"],"items":items})
    }
    pub fn editor(&self) -> String {
        let d = &self.edit;
        if d.is_null() {
            return "<main>Day unavailable</main>".into();
        }
        let mut items = String::new();
        for (i, r) in rows(&d["items"]).iter().enumerate() {
            let e = self.lift(&r["exerciseId"]);
            items += &tpl(
                html!("edit-item"),
                &fields! {"first":if i==0{"disabled"}else{""},"last":if i+1==rows(&d["items"]).len(){"disabled"}else{""},"i":i,"lift":val(&e["name"]),"gear":cap(s(&e["equipment"])),"muscle":cap(s(&e["muscleGroup"])),"sets":r["sets"],"min":r["repMin"],"max":r["repMax"],"unit":self.unit(),"weight":if r["weightKg"].is_null(){"–".into()}else{let step=if self.unit()=="lb"{5.}else{2.5};round((f(&r["weightKg"])*self.factor()/step).round()*step)},"rest":clock(r["rest"].as_i64().unwrap_or(90)),"inherit":if r["rest"].is_null(){" · default"}else{""},"note":val(&r["notes"])},
            );
        }
        let mut vars =
            fields! {"items":items,"label":val(&d["label"]),"count":rows(&d["items"]).len()};
        for i in 0..7 {
            vars.insert(format!("w{i}"), (d["weekday"] == i).to_string());
        }
        tpl(html!("edit"), &vars)
    }
    fn change_editor(&mut self, cmd: &str, i: usize) -> V {
        let factor = self.factor();
        let step = if self.unit() == "lb" { 5. } else { 2.5 };
        let d = &mut self.edit;
        let fields = &self.env["fields"];
        if !fields["label"].is_null() {
            d["label"] = fields["label"].clone()
        }
        let items = d["items"].as_array_mut().unwrap();
        for (j, r) in items.iter_mut().enumerate() {
            let note = &fields[format!("note{j}")];
            if !note.is_null() && s(&r["notes"]) != s(note) {
                r["notes"] = note.clone()
            }
        }
        match cmd {
            "save" | "replace" => {
                d["unscheduleOthers"] = json!(cmd == "replace");
                return json!({"write":d});
            }
            "wd" => d["weekday"] = if d["weekday"] == i { V::Null } else { json!(i) },
            "up" if i > 0 => items.swap(i, i - 1),
            "down" if i + 1 < items.len() => items.swap(i, i + 1),
            "remove" => {
                items.remove(i);
            }
            "add" => self.panel = "add".into(),
            "choose" => {
                items.push(json!({"exerciseId":i,"sets":3,"repMin":8,"repMax":12}));
                self.panel.clear()
            }
            _ if i < items.len() => {
                let r = &mut items[i];
                let sign = if cmd.ends_with('+') { 1 } else { -1 };
                match cmd {
                    "sets+" | "sets-" => r["sets"] = json!((n(&r["sets"]) + sign).clamp(1, 10)),
                    "min-" => r["repMin"] = json!((n(&r["repMin"]) - 1).max(1)),
                    "max+" => r["repMax"] = json!((n(&r["repMax"]) + 1).min(30)),
                    "load+" | "load-" => {
                        let v = ((f(&r["weightKg"]) * factor / step).round() + sign as f64) * step
                            / factor;
                        r["weightKg"] = if v > 0. { json!(v) } else { V::Null }
                    }
                    "rest+" | "rest-" => {
                        let secs = (r["rest"].as_i64().unwrap_or(90) + sign * 15).clamp(0, 3600);
                        r["rest"] = if secs == 90 { V::Null } else { json!(secs) }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        json!({})
    }
    pub fn action(&mut self, cmd: &str, i: usize) -> V {
        if self.path().starts_with("/plan/edit/") {
            return self.change_editor(cmd, i);
        }
        let fields = &self.env["fields"];
        let payload = match cmd {
            "lb" | "kg" => json!({"op":"units","units":cmd}),
            "bw" => {
                json!({"op":"bodyweight","date":self.today(),"weightKg":s(&fields[format!("bw{i}")]).parse::<f64>().unwrap_or_default()/self.factor()})
            }
            "oura-connect" | "oura-disconnect" => json!({"op":cmd}),
            "oura-sync" => {
                let month = s(&self.env["query"]["month"]);
                let selected = if Date::parse(&format!("{month}-01")).is_some() {
                    month
                } else {
                    &self.today()[..7]
                };
                json!({"op":cmd,"month":selected})
            }
            "coach-toggle" => json!({"op":"coach","enabled":self.data["coach"]["enabled"]!=true}),
            "share" => {
                json!({"op":"coach","shareRecovery":self.data["coach"]["shareRecovery"]!=true})
            }
            "setup" => {
                let mut p = fields.clone();
                for key in [
                    "ageYears",
                    "trainingAgeYears",
                    "layoffMonths",
                    "heightCm",
                    "sessionMinutes",
                    "daysPerWeek",
                ] {
                    p[key] = json!(s(&fields[key]).parse::<f64>().ok())
                }
                p["bodyweightKg"] = json!(
                    s(&p["bodyweight"])
                        .parse::<f64>()
                        .ok()
                        .map(|v| v.clamp(20., 500.)
                            * if p["units"] == "kg" { 1. } else { 0.45359237 })
                );
                json!({"op":"profile","profile":p})
            }
            "equipment" => {
                let mut eq = vec![json!({"name":"Bodyweight","category":"bodyweight"})];
                for p in rows(&catalog()["presets"]) {
                    if fields[s(&p["id"])] == true {
                        eq.push(json!({"category":p["category"],"name":p["name"]}))
                    }
                }
                for x in s(&fields["custom"])
                    .split([',', '\n'])
                    .map(str::trim)
                    .filter(|x| !x.is_empty())
                {
                    eq.push(json!({"category":"other","name":x}))
                }
                json!({"op":"equipment","equipment":eq})
            }
            "provider" => {
                self.ui = json!({"provider":i});
                return json!({});
            }
            "ai-link" | "ai-model" | "ai-remove" => {
                let model = if fields["model"] == "other" {
                    s(&fields["modelId"]).trim()
                } else {
                    s(&fields["model"])
                };
                self.ui["model"] = json!(model);
                json!({"op":cmd,"account":self.data["profile"]["id"],"provider":self.selected_api().map(|p|p.api),"model":model})
            }
            "connect" => {
                let mut scopes = vec!["training:read"];
                if fields["recovery"] == true {
                    scopes.push("recovery:read")
                }
                if fields["write"] == true {
                    scopes.push("training:write")
                }
                json!({"op":"connect","scopes":scopes,"name":fields["name"]})
            }
            "revoke" => {
                if self.ui["confirm"] != i {
                    self.ui["confirm"] = json!(i);
                    return json!({});
                }
                json!({"op":"revoke","id":i})
            }
            "activate" => {
                if rows(&self.spec()["week"])
                    .iter()
                    .any(|day| rows(&day["exercises"]).is_empty())
                {
                    self.message = "No matching lifts. Check your equipment.".into();
                    return json!({});
                }
                json!({"op":"activate","spec":self.spec(),"programId":self.data["program"]["id"]})
            }
            _ => return json!({}),
        };
        json!({"write":payload})
    }
    pub fn response(&mut self) -> V {
        let result = &self.env["result"];
        if let Some(error) = result["error"].as_str() {
            self.message = error.into();
            return json!({});
        }
        match s(&self.env["op"]) {
            "exercise" => {
                let i = n(&result["id"]) as usize;
                return if self.path() == "/" {
                    self.workout("choose", i)
                } else {
                    self.change_editor("choose", i)
                };
            }
            "edit" if result["status"] == "weekday-taken" => self.panel = "conflict".into(),
            "edit" => return json!({"go":"/plan"}),
            "profile" | "equipment" => self.message = "Saved.".into(),
            "activate" => self.message = "Done - this is now your active plan.".into(),
            "oura-connect"
                if s(&result["url"]).starts_with("https://cloud.ouraring.com/oauth/authorize?") =>
            {
                return json!({"go":result["url"]});
            }
            "oura-disconnect" => {
                self.message = "Disconnected. Saved readings are still here.".into()
            }
            "oura-sync" => {
                self.message = match s(&result["status"]) {
                    "synced" => "Readings updated.",
                    "partial" => "Some readings updated. Unavailable readings were kept.",
                    "recent" => "Already checked within the last 15 minutes.",
                    "reconnect" => "Reconnect your Oura account to update readings.",
                    _ => "Sync failed. Saved readings were kept.",
                }
                .into()
            }
            "proposal"
                if result["status"] == "applied"
                    && self.data["coach"]["available"].is_boolean() =>
            {
                self.ui = V::Null;
            }
            "proposal" if result["status"] == "expired" => {
                self.message = "Workout changed. Ask for a new suggestion.".into()
            }
            "ai-link" | "ai-model" | "ai-remove" => self.ui = V::Null,
            "connect" => self.message = s(&result["token"]).into(),
            "note" => return json!({"silent":true}),
            "finish" | "undo" | "resume" | "discard" => {
                self.panel.clear();
                self.ui = V::Null;
                return json!({"rest":0});
            }
            "log" => {
                let i = n(&self.ui["focus"]) as usize;
                let day = self.day(self.date(), true);
                let item = &day["items"][i];
                let rest = item["restSeconds"].as_i64().unwrap_or(90);
                let count = self.slot_sets(item).len();
                if count >= self.goal(item) {
                    self.ui["focus"] = json!((i + 1) % rows(&day["items"]).len().max(1))
                }
                return json!({"rest":n(&self.env["now"])+1000*rest,"seconds":rest});
            }
            _ => {}
        }
        json!({})
    }
}
