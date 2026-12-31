// The review environment has one synthetic athlete. One transaction per
// command serializes writes from tabs. This is not the production schema.
use serde_json::{Value as V, json};
use std::collections::HashSet;
#[path = "coach.rs"]
mod coach;
pub type Outcome = Result<V, &'static str>;

fn rows<'a>(s: &'a V, k: &str) -> &'a [V] {
    s[k].as_array().expect("review collection")
}
fn list<'a>(s: &'a mut V, k: &str) -> &'a mut Vec<V> {
    s[k].as_array_mut().expect("review collection")
}
fn next(s: &mut V) -> i64 {
    let n = s["counter"].as_i64().unwrap() + 1;
    s["counter"] = json!(n);
    n
}
fn number(v: &V, min: i64, max: i64) -> Result<i64, &'static str> {
    v.as_i64()
        .filter(|x| (min..=max).contains(x))
        .ok_or("Number outside its allowed range")
}
fn text(v: &V, max: usize) -> Result<&str, &'static str> {
    v.as_str()
        .map(str::trim)
        .filter(|x| !x.is_empty() && x.len() <= max)
        .ok_or("Enter a valid name or value")
}
fn day_index(s: &V, id: &V) -> Result<usize, &'static str> {
    rows(s, "days")
        .iter()
        .position(|d| d["id"] == *id)
        .ok_or("Routine unavailable")
}
fn has_sets(s: &V, id: &V) -> bool {
    rows(s, "sets")
        .iter()
        .any(|v| v["sessionId"] == *id && v["removed"] != true)
}
fn slot(v: &V) -> &V {
    if v["substitutedForExerciseId"].is_null() {
        &v["exerciseId"]
    } else {
        &v["substitutedForExerciseId"]
    }
}
fn exercise(s: &mut V, v: &V) -> Outcome {
    let name = text(&v["name"], 140)?;
    if let Some(found) = rows(s, "exercises")
        .iter()
        .find(|e| e["name"].as_str().unwrap().eq_ignore_ascii_case(name))
    {
        return Ok(found.clone());
    }
    let row = json!({"id":next(s),"name":name,"equipment":text(&v["equipment"],32)?,"muscleGroup":text(&v["muscleGroup"],32)?});
    list(s, "exercises").push(row.clone());
    Ok(row)
}
fn items(s: &mut V, raw: &V, generated: bool) -> Outcome {
    let input = raw
        .as_array()
        .filter(|a| a.len() <= 60)
        .ok_or("Invalid exercise list")?;
    let mut result = vec![];
    let mut seen = HashSet::new();
    for v in input {
        let id = if generated {
            exercise(s, v)?["id"].clone()
        } else {
            v["exerciseId"].clone()
        };
        if !rows(s, "exercises").iter().any(|e| e["id"] == id) || !seen.insert(id.clone()) {
            return Err("Choose different exercises for each slot");
        }
        let low = number(&v[if generated { "repsMin" } else { "repMin" }], 1, 1000)?;
        let high = number(&v[if generated { "repsMax" } else { "repMax" }], low, 1000)?;
        let rest = &v[if generated { "restSeconds" } else { "rest" }];
        if !rest.is_null() {
            number(rest, 0, 3600)?;
        }
        let mut kg = v["weightKg"].clone();
        if generated && let Some(load) = v["startingLoad"]["value"].as_f64() {
            kg = json!(if v["startingLoad"]["unit"] == "lb" {
                load * 0.45359237
            } else {
                load
            })
        }
        if !kg.is_null() && !kg.as_f64().is_some_and(|n| (0.0..=1500.).contains(&n)) {
            return Err("Invalid starting load");
        }
        let note = if generated && v["notes"].is_null() {
            &v["rationale"]
        } else {
            &v["notes"]
        };
        result.push(json!({"exerciseId":id,"plannedId":next(s),"targetSets":number(&v["sets"],1,100)?,
            "targetRepsMin":low,"targetRepsMax":high,"targetWeight":kg,"restSeconds":rest,"notes":note}));
    }
    Ok(V::Array(result))
}
fn activate(s: &mut V, input: &V) -> Outcome {
    let spec = &input["spec"];
    if s["program"]["id"] != input["programId"] {
        return Err("Plan changed. Reload the preview.");
    }
    if spec["meta"]["status"]
        .as_str()
        .unwrap_or("")
        .trim()
        .to_uppercase()
        .starts_with("ARCHIVED")
    {
        return Err("Archived plans cannot be activated");
    }
    let week = spec["week"]
        .as_array()
        .filter(|a| !a.is_empty() && a.len() <= 7)
        .ok_or("Invalid training week")?;
    let program = next(s);
    let mut weekdays = HashSet::new();
    for d in week {
        let wd = &d["weekday"];
        if !wd.is_null() && !weekdays.insert(number(wd, 0, 6)?) {
            return Err("A weekday can only be assigned once");
        }
        let day = json!({"programId":program,"id":next(s),"label":text(&d["label"],120)?,"weekday":wd,"dayOrder":d["dayOrder"],
            "version":1,"items":items(s,&d["exercises"],true)?});
        list(s, "days").push(day)
    }
    s["program"] = json!({"id":program,"name":text(&spec["program"]["name"],240)?,"description":spec["program"]["description"]});
    // Keep actual workouts, release abandoned picks on the retired program.
    let real: HashSet<_> = rows(s, "sets")
        .iter()
        .filter(|r| r["removed"] != true)
        .map(|r| r["sessionId"].clone())
        .collect();
    list(s, "sessions").retain(|r| real.contains(&r["id"]));
    Ok(json!({"ok":true}))
}
fn edit(s: &mut V, v: &V) -> Outcome {
    let i = day_index(s, &v["dayId"])?;
    let d = &s["days"][i];
    if d["programId"] != s["program"]["id"] || d["version"] != v["version"] {
        return Err("This day changed. Reload before saving.");
    }
    let wd = &v["weekday"];
    if !wd.is_null() {
        number(wd, 0, 6)?;
    }
    let taken: Vec<_> = rows(s, "days")
        .iter()
        .filter(|r| {
            !wd.is_null()
                && r["weekday"] == *wd
                && r["programId"] == d["programId"]
                && r["id"] != d["id"]
        })
        .cloned()
        .collect();
    if !taken.is_empty() && v["unscheduleOthers"] != true {
        return Ok(json!({"status":"weekday-taken","taken":taken}));
    }
    let updated = items(s, &v["items"], false)?;
    for other in list(s, "days") {
        if taken.iter().any(|x| x["id"] == other["id"]) {
            other["weekday"] = V::Null;
            other["version"] = json!(other["version"].as_i64().unwrap() + 1);
        }
    }
    let d = &mut s["days"][i];
    d["weekday"] = wd.clone();
    d["label"] = json!(text(&v["label"], 120)?);
    d["items"] = updated;
    d["version"] = json!(d["version"].as_i64().unwrap() + 1);
    Ok(json!({"status":"saved","unscheduled":taken}))
}
fn record(s: &mut V, v: &V, now: i64) -> Outcome {
    let token = text(&v["idempotencyKey"], 160)?;
    if let Some(old) = rows(s, "sets")
        .iter()
        .find(|r| r["idempotencyKey"] == token)
    {
        if old["sessionId"] != v["sessionId"]
            || old["removed"] == true
            || old["exerciseId"] != v["exerciseId"]
            || slot(old) != slot(v)
        {
            return Err("This tap is no longer current");
        }
        return Ok(old.clone());
    }
    let d = &s["days"][day_index(s, &v["routineDayId"])?];
    if !rows(d, "items").iter().any(|e| e["exerciseId"] == *slot(v))
        || v["substitutedForExerciseId"] == v["exerciseId"]
    {
        return Err("Reload this routine before logging");
    }
    let ex = rows(s, "exercises")
        .iter()
        .find(|e| e["id"] == v["exerciseId"])
        .ok_or("Unknown lift")?;
    let load = match v["weightKg"].as_f64() {
        Some(x) if x > 0. && x <= 1500. => json!(x),
        _ if ex["equipment"] == "bodyweight"
            && (v["weightKg"].is_null() || v["weightKg"].as_f64() == Some(0.)) =>
        {
            V::Null
        }
        _ => return Err("Set a weight before logging this lift"),
    };
    let ordinal = rows(s, "sets")
        .iter()
        .filter(|r| r["sessionId"] == v["sessionId"] && slot(r) == slot(v) && r["removed"] != true)
        .count()
        + 1;
    let row = json!({"id":next(s),"logged":true,"sessionId":v["sessionId"],"exerciseId":v["exerciseId"],
       "substitutedForExerciseId":v["substitutedForExerciseId"],"weightKg":load,"reps":number(&v["reps"],1,1000)?,
       "setNumber":ordinal,"loggedAt":now,"idempotencyKey":token});
    list(s, "sets").push(row.clone());
    Ok(row)
}
pub fn apply(s: &mut V, v: &V, now: i64) -> Outcome {
    let op = text(&v["op"], 32)?;
    let day = &v["routineDayId"];
    let date = &v["date"];
    let ok = json!({"ok":true});
    match op {
        "start" | "discard" => {
            if let Some(i) = rows(s, "sessions").iter().position(|r| r["date"] == *date) {
                let session = &s["sessions"][i];
                if op == "start" && session["routineDayId"] == *day {
                    return Ok(session["id"].clone());
                }
                if has_sets(s, &session["id"]) {
                    return Err("This day already has logged sets");
                }
                list(s, "sessions").remove(i);
            }
            if op == "discard" {
                return Ok(ok);
            }
            if s["days"][day_index(s, day)?]["programId"] != s["program"]["id"] {
                return Err("This plan has changed");
            }
            let id = next(s);
            list(s, "sessions").push(
                json!({"id":id,"date":date,"routineDayId":day,"startedAt":now,"completedAt":null,"overrides":[],"changes":[]}),
            );
            Ok(json!(id))
        }
        "log" | "finish" | "resume" => {
            let id = &v["sessionId"];
            let i = rows(s, "sessions")
                .iter()
                .position(|r| r["id"] == *id && r["routineDayId"] == *day)
                .ok_or("Session changed. Reload the page.")?;
            let session = &s["sessions"][i];
            if op == "resume" {
                if let Some(end) = session["completedAt"].as_i64() {
                    let start = session["startedAt"].as_i64().unwrap();
                    s["sessions"][i]["startedAt"] = json!(now - (end - start).max(0));
                    s["sessions"][i]["completedAt"] = V::Null;
                }
                return Ok(ok);
            }
            if !session["completedAt"].is_null() {
                return Err("Session already finished");
            }
            if op == "log" {
                return record(s, v, now);
            }
            if !has_sets(s, id) {
                list(s, "sessions").remove(i);
                return Ok(json!("discarded"));
            }
            s["sessions"][i]["completedAt"] = json!(now);
            Ok(json!("completed"))
        }
        "undo" => {
            let Some(i) = rows(s, "sets")
                .iter()
                .position(|r| r["id"] == v["id"] && r["removed"] != true)
            else {
                return Ok(ok);
            };
            let row = &s["sets"][i];
            if !rows(s, "sessions")
                .iter()
                .any(|r| r["id"] == row["sessionId"] && r["completedAt"].is_null())
                || rows(s, "sets")[i + 1..].iter().any(|r| {
                    r["sessionId"] == row["sessionId"]
                        && slot(row) == slot(r)
                        && r["removed"] != true
                })
            {
                return Err("Only the latest set of an open slot can be undone");
            }
            s["sets"][i]["removed"] = json!(true);
            Ok(ok)
        }
        "exercise" => exercise(s, v),
        "activate" => activate(s, v),
        "edit" => edit(s, v),
        "units" if v["units"] == "kg" || v["units"] == "lb" => {
            s["profile"]["units"] = v["units"].clone();
            Ok(ok)
        }
        "note" => {
            let id = &v["exerciseId"];
            if !rows(s, "exercises").iter().any(|e| e["id"] == *id) {
                return Err("Unknown exercise");
            }
            let note = v["note"].as_str().ok_or("Invalid note")?.trim();
            if note.len() > 4096 {
                return Err("Note too long");
            }
            let notes = list(s, "notes");
            notes.retain(|n| n["exerciseId"] != *id || n["date"] != *date);
            if !note.is_empty() {
                notes.push(json!({"date":date,"exerciseId":id,"note":note}))
            }
            Ok(ok)
        }
        "bodyweight" => {
            let kg = v["weightKg"]
                .as_f64()
                .filter(|x| *x > 0. && *x <= 1000.)
                .ok_or("Check weight")?;
            let values = list(s, "bodyweight");
            values.retain(|r| r["date"] != *date);
            values.push(json!({"date":date,"weightKg":kg}));
            Ok(ok)
        }
        "profile" => {
            let profile = &v["profile"];
            text(&profile["name"], 120)?;
            if !matches!(
                profile["goal"].as_str(),
                Some("general" | "recomp" | "hypertrophy" | "strength")
            ) {
                return Err("Choose a goal");
            }
            let saved = &mut s["profile"];
            saved["name"] = json!(text(&profile["name"], 120)?);
            saved["goal"] = profile["goal"].clone();
            for (key, options) in [
                (
                    "experience",
                    &["beginner", "returning", "intermediate", "advanced"][..],
                ),
                ("sex", &["male", "female", "other"][..]),
                ("units", &["kg", "lb"][..]),
            ] {
                let choice = profile[key].as_str().filter(|v| options.contains(v));
                if key == "units" && choice.is_none() {
                    return Err("Choose kg or lb");
                }
                saved[key] = json!(choice);
            }
            for (key, low, high) in [
                ("daysPerWeek", 1, 7),
                ("sessionMinutes", 15, 180),
                ("ageYears", 12, 100),
                ("heightCm", 100, 250),
                ("trainingAgeYears", 0, 60),
                ("layoffMonths", 0, 600),
            ] {
                saved[key] = json!(
                    profile[key]
                        .as_f64()
                        .map(|n| n.clamp(low as f64, high as f64))
                );
            }
            saved["bodyweightKg"] = json!(
                profile["bodyweightKg"]
                    .as_f64()
                    .filter(|x| *x > 0. && *x <= 500.)
            );
            for key in ["injuries", "goalNotes"] {
                saved[key] = json!(
                    profile[key]
                        .as_str()
                        .map(str::trim)
                        .filter(|x| !x.is_empty())
                );
            }
            Ok(ok)
        }
        "equipment" => {
            let inventory = v["equipment"].as_array().ok_or("Invalid equipment")?;
            for item in inventory {
                text(&item["name"], 200)?;
                text(&item["category"], 40)?;
            }
            s["equipment"] = v["equipment"].clone();
            Ok(ok)
        }
        "coach" => coach::preferences(s, v),
        "chat" => coach::chat(s, v),
        "proposal" => coach::proposal(s, v),
        "reverse" => coach::undo(s, v),
        "connect" => {
            let name = text(&v["name"], 100)?;
            let id = next(s);
            let scopes = v["scopes"].as_array().ok_or("Missing scope")?;
            if !scopes.iter().all(|k| {
                matches!(
                    k.as_str(),
                    Some("training:read" | "training:write" | "recovery:read")
                )
            }) {
                return Err("Unknown scope");
            }
            list(s,"connections").push(json!({"id":id,"name":name,"scopes":scopes,"expiresAt":v["expires"],"revokedAt":null}));
            Ok(json!({"token":format!("DEMO-ONLY-{id}-NO-ACCESS")}))
        }
        "revoke" => {
            let connections = list(s, "connections");
            let index = connections
                .iter()
                .position(|r| r["id"] == v["id"])
                .ok_or("Unknown connection")?;
            connections.remove(index);
            Ok(ok)
        }
        _ => Err("Unknown operation"),
    }
}

pub fn seed(dates: &[String], weekday: usize, now: i64) -> V {
    let mut catalog: Vec<V> = serde_json::from_str(include_str!("catalog.json")).unwrap();
    for (i, e) in catalog.iter_mut().enumerate() {
        e["id"] = json!(i + 1)
    }
    let mut s = json!({"counter":1000,"revision":1,"profile":{"id":1,"name":"Demo","units":"kg","goal":"general","daysPerWeek":3,"sessionMinutes":45,"experience":"intermediate","injuries":null,"goalNotes":null},
      "equipment":[{"category":"bodyweight","name":"Bodyweight"},{"category":"dumbbell","name":"Dumbbells"},{"category":"other","name":"Adjustable bench"}],
      "exercises":catalog,"sets":[],"sessions":[],"notes":[],"bodyweight":[],"days":[],"program":{"id":1,"name":"Full body · Three days","description":"Synthetic review week"},
      "recovery":[],"messages":[],"coach":{"configured":true,"enabled":false,"shareRecovery":false},"connections":[]});
    let routines = [
        [
            "Goblet Squat",
            "Dumbbell Bench Press",
            "One-Arm Dumbbell Row",
        ],
        [
            "Push-Up",
            "Dumbbell Romanian Deadlift",
            "Incline Dumbbell Press",
        ],
        [
            "Chest-Supported Dumbbell Row",
            "Bulgarian Split Squat",
            "Dumbbell Fly",
        ],
    ];
    for (i, names) in routines.iter().enumerate() {
        let mut plan = vec![];
        for name in names {
            let e = rows(&s, "exercises")
                .iter()
                .find(|e| e["name"] == *name)
                .expect("seed exercise");
            plan.push(json!({"exerciseId":e["id"],"sets":3,"repMin":8,"repMax":10,"weightKg":if *name=="Push-Up"{V::Null}else{json!(20)},"rest":null,"notes":null}));
        }
        let items = items(&mut s, &json!(plan), false).unwrap();
        list(&mut s,"days").push(json!({"id":i+1,"dayOrder":i+1,"programId":1,"weekday":(weekday+2*i)%7,"label":(["Full body","Strength","Upper & lower"][i]),"version":1,"items":items}));
    }
    for i in (0..dates.len()).rev() {
        let date = &dates[i];
        if i < 30 {
            list(&mut s,"recovery").push(json!({"day":date,"sleepScore":80+(i*7)%15,"readinessScore":75+(i*4)%20,"hrv":55+i%8,"sleepSeconds":25300+(i*1379)%4200,"restingHeartRate":57+i%5,"steps":5500+(i*893)%5000}));
        }
        if i % 4 == 0 && i > 0 {
            list(&mut s, "bodyweight").push(json!({"date":date,"weightKg":72.0+i as f64*0.04}))
        }
        if i == 0 || ![0, 3, 5].contains(&(i % 7)) {
            continue;
        }
        let day = match i % 7 {
            0 => 1,
            5 => 2,
            _ => 3,
        };
        let start = now - i as i64 * 86400000;
        let id = apply(
            &mut s,
            &json!({"op":"start","date":date,"routineDayId":day}),
            start,
        )
        .unwrap();
        let lifts = s["days"][day - 1]["items"].as_array().unwrap().clone();
        for item in lifts {
            for n in 0..3 {
                let row = json!({"op":"log","sessionId":id,"routineDayId":day,"exerciseId":item["exerciseId"],
                "weightKg":if item["targetWeight"].is_null(){0.}else{20.-(i/14) as f64*2.5},
                "reps":8+(i+n)%3,"idempotencyKey":format!("seed-{i}-{}-{n}",item["exerciseId"])});
                apply(&mut s, &row, start + 1000).unwrap();
            }
        }
        apply(
            &mut s,
            &json!({"op":"finish","sessionId":id,"routineDayId":day}),
            start + 2300000,
        )
        .unwrap();
    }
    s
}
