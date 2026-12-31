use super::*;
pub fn catalog() -> V {
    serde_json::from_str(include_str!("../catalog.json")).unwrap()
}
pub fn equipped(data: &V, p: &V) -> bool {
    rows(&data["equipment"]).iter().any(|r| {
        r["name"] == p["name"]
            || r["name"] == p["label"]
            || s(&r["name"]).to_lowercase().contains(s(&p["capability"]))
    })
}
// Match capability aliases independently of the preset checkboxes.
fn capabilities(data: &V) -> Vec<&'static str> {
    let mut out = vec!["bodyweight"];
    for key in [
        "dumbbell",
        "barbell",
        "kettlebell",
        "cable",
        "smith",
        "bench",
        "leg-curl",
        "leg-press",
        "leg-extension",
        "shoulder-press-machine",
        "pulldown",
        "pullup-bar",
        "band",
    ] {
        let aliases: &[&str] = match key {
            "leg-curl" => &["leg curl", "hamstring curl"],
            "leg-press" => &["leg press"],
            "leg-extension" => &["leg extension", "knee extension"],
            "shoulder-press-machine" => &["shoulder press", "overhead press machine"],
            "pulldown" => &["lat pull"],
            "pullup-bar" => &[
                "pull-up", "pullup", "pull up", "chin-up", "chinup", "chin up",
            ],
            _ => &[],
        };
        if rows(&data["equipment"]).iter().any(|item| {
            let name = s(&item["name"]).to_lowercase();
            name.contains(key)
                || aliases.iter().any(|a| name.contains(a))
                || item["category"] == key
        }) {
            out.push(key)
        }
    }
    out
}
impl App {
    pub fn spec(&self) -> V {
        let lib = catalog();
        let profile = &self.data["profile"];
        let days = n(&profile["daysPerWeek"]).clamp(1, 6) as usize;
        let split = &lib["splits"][days - 1];
        let minutes = n(&profile["sessionMinutes"]);
        let max = ((minutes + 4) / 9).clamp(4, 8) as usize;
        let caps = capabilities(&self.data);
        let available: Vec<_> = rows(&lib["library"])
            .iter()
            .filter(|e| rows(&e["requires"]).iter().all(|r| caps.contains(&s(r))))
            .collect();
        let mut week = vec![];
        let mut flags = Vec::new();
        let mut dropped = Vec::new();
        let regions = affected(s(&profile["injuries"]));
        let mut used = Vec::new();
        let goal = s(&profile["goal"]);
        let level = s(&profile["experience"]);
        for (index, d) in rows(&split["days"]).iter().enumerate() {
            let mut exercises = vec![];
            let mut today = vec![];
            for slot in rows(&d["slots"]) {
                if exercises.len() >= max {
                    break;
                }
                let patterns = rows(&slot["patterns"]);
                let choices = available
                    .iter()
                    .filter(|e| e["muscleGroup"] == slot["muscle"])
                    .filter_map(|e| {
                        let primary = e["role"] == slot["role"] && patterns.contains(&e["pattern"]);
                        let fallback = patterns
                            .iter()
                            .any(|p| rows(&lib["fallback"][s(p)]).contains(&e["pattern"]));
                        (primary || fallback).then_some((
                            !primary,
                            used.contains(&s(&e["name"])),
                            *e,
                        ))
                    });
                let Some((_, _, e)) = choices.min_by_key(|(fallback, repeat, e)| {
                    (*fallback, today.contains(&s(&e["name"])), *repeat)
                }) else {
                    continue;
                };
                let name = s(&e["name"]);
                if today.contains(&name) {
                    continue;
                }
                let affected = regions
                    .iter()
                    .any(|rule| rule.1.contains(&s(&e["pattern"])));
                if affected {
                    if slot["optional"] == true && !exercises.is_empty() {
                        if !dropped.contains(&name) {
                            dropped.push(name)
                        }
                        continue;
                    }
                    if !flags.contains(&name) {
                        flags.push(name)
                    }
                }
                today.push(name);
                used.push(name);
                let compound = e["role"] == "compound";
                let (mut sets, mut low, mut high, mut rir, rest) = match (goal, compound) {
                    ("strength", true) => (4, 4, 6, 2, 180),
                    ("strength", false) => (3, 8, 12, 1, 90),
                    ("hypertrophy", true) => (4, 6, 10, 1, 120),
                    ("hypertrophy", false) => (3, 10, 15, 1, 75),
                    (_, true) => (3, 8, 12, 2, 105),
                    _ => (3, 12, 15, 1, 75),
                };
                if e["repBias"] == "high" {
                    low = 12;
                    high = 20;
                    rir = 1
                }
                if e["repBias"] == "low" {
                    high = high.min(8)
                }
                if matches!(level, "beginner" | "returning") || f(&profile["layoffMonths"]) >= 6. {
                    sets -= 1
                }
                if level == "advanced" && compound {
                    sets += 1
                }
                exercises.push(json!({"name":name,"equipment":e["equipment"],"muscleGroup":e["muscleGroup"],"sets":sets,"repsMin":low,"repsMax":high,"restSeconds":rest,"rir":rir,"rationale":e["rationale"]}));
            }
            week.push(json!({"dayOrder":index+1,"weekday":lib["spreads"][days.to_string()][index],"label":d["label"],"focus":d["focus"],"exercises":exercises}))
        }
        let label = match goal {
            "strength" => "Strength",
            "hypertrophy" => "Hypertrophy",
            "recomp" => "Recomp",
            _ => "General Fitness",
        };
        let title = format!(
            "Auto Plan - {} {days}-day ({label})",
            s(&split["splitName"])
        );
        json!({"program":{"name":title},"week":week,"goal":label,"split":split["splitName"],"max":max,"caps":caps,"flagged":flags,"dropped":dropped})
    }
    pub fn coach(&self) -> String {
        let spec = self.spec();
        let p = &self.data["profile"];
        let mut week = String::new();
        for d in rows(&spec["week"]) {
            let mut lifts = String::new();
            for e in rows(&d["exercises"]) {
                lifts += &tpl(
                    html!("exercise"),
                    &fields! {"lift":val(&e["name"]),"gear":gear(e),"reason":val(&e["rationale"]),"target":format!("{} × {}–{}",e["sets"],e["repsMin"],e["repsMax"]),"rest":format!("RIR {} · rest {}",e["rir"],clock(n(&e["restSeconds"])))},
                );
            }
            week += &tpl(
                html!("routine"),
                &fields! {"label":val(&d["label"]),"wd":wd(&d["weekday"]),"focus":val(&d["focus"]),"lifts":lifts},
            );
        }
        let mut chips = String::new();
        for c in rows(&spec["caps"]) {
            chips += &format!(
                "<span class='rounded-full border border-line bg-inset px-3 py-1 text-xs font-semibold text-ink-2'>{}</span>",
                cap(s(c))
            )
        }
        let card = |color: &str, title: String, desc: String| {
            format!(
                "<div class='flex gap-3 rounded-card border border-line bg-card p-4'><span class='mt-[5px] h-2 w-2 flex-shrink-0 rounded-full bg-{color}'></span><div class='min-w-0'><div class='font-display text-sm font-bold leading-tight'>{title}</div><div class='mt-1 text-meta text-ink-2'>{desc}</div></div></div>"
            )
        };
        let mut check = String::new();
        let today = Date::parse(self.today()).unwrap();
        let total = n(&p["daysPerWeek"]);
        let trained = (0..7).filter(|i| self.real(today.shift(-i))).count() as i64;
        for day in self.days() {
            for item in rows(&day["items"]) {
                let mut history = Vec::new();
                for sess in self.list("sessions").iter().rev() {
                    let sets: Vec<_> = self
                        .sets(&sess["id"])
                        .into_iter()
                        .filter(|r| r["exerciseId"] == item["exerciseId"])
                        .collect();
                    if !sets.is_empty() {
                        history.push((
                            sets.iter().map(|r| f(&r["weightKg"])).fold(0., f64::max),
                            sets.iter().map(|r| n(&r["reps"])).max().unwrap(),
                        ));
                    }
                    if history.len() == 3 {
                        break;
                    }
                }
                if history.len() == 3
                    && history
                        .iter()
                        .all(|v| v.0 == history[0].0 && v.1 <= n(&item["targetRepsMax"]))
                    && check.is_empty()
                {
                    check += &card(
                        "warn",
                        format!(
                            "{} has stalled",
                            val(&self.lift(&item["exerciseId"])["name"])
                        ),
                        format!(
                            "3 sessions at the same weight without breaking {} reps. Drop the load about 10% and build back up - you'll clear the old top set within a couple of weeks.",
                            item["targetRepsMax"]
                        ),
                    );
                }
            }
        }
        check += &card(
            "accent-mark",
            format!("{trained} of {total} sessions this week"),
            if trained >= total {
                "Weekly target met.".into()
            } else {
                format!(
                    "{} more to hit your weekly target - you've got the days for it.",
                    total - trained
                )
            },
        );
        for (key, title) in [
            ("dropped", "Optional exercises omitted"),
            ("flagged", "Review these exercises against your limitations"),
        ] {
            let list = rows(&spec[key])
                .iter()
                .map(val)
                .collect::<Vec<_>>()
                .join(", ");
            if !list.is_empty() {
                check = card("warn", title.into(), list) + &check
            }
        }
        tpl(
            html!("coach"),
            &fields! {"title":val(&spec["program"]["name"]),"name":val(&p["name"]),"goal":val(&spec["goal"]).replace("Fitness","fitness"),"level":cap(s(&p["experience"])),"days":total,"minutes":n(&p["sessionMinutes"]),"n":spec["max"],"split":val(&spec["split"]),"checkin":check,"gear":chips,"week":week},
        )
    }
}

// ReFit lib/injury-rules.ts uses case-insensitive substring matching.
type Rule = (&'static [&'static str], &'static [&'static str]);
fn affected(text: &str) -> Vec<Rule> {
    let lower = text.to_lowercase();
    let rules: [Rule; 7] = [
        (
            &["knee", "patella", "acl", "mcl", "meniscus"],
            &["squat", "quad-iso"],
        ),
        (
            &[
                "shoulder",
                "rotator",
                "impingement",
                "labrum",
                "ac joint",
                "delt",
            ],
            &["horizontal-push", "vertical-push", "chest-iso", "side-delt"],
        ),
        (
            &["back", "lumbar", "spine", "disc", "sciatic", "erector"],
            &["hinge", "squat"],
        ),
        (&["hip", "glute", "groin", "adductor"], &["squat", "hinge"]),
        (
            &["elbow", "golfer", "bicep tendon", "tricep tendon"],
            &["biceps", "triceps"],
        ),
        (&["wrist", "carpal"], &["horizontal-push", "vertical-push"]),
        (&["ankle", "achilles", "calf strain"], &["calf", "squat"]),
    ];
    rules
        .into_iter()
        .filter(|(words, _)| words.iter().any(|w| lower.contains(w)))
        .collect()
}
