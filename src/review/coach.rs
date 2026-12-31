// Local, deterministic exercise of the original consent, chat, proposal and
// undo flows. No credentials, inference provider, or changes to recorded sets.
use super::*;

pub fn preferences(s: &mut V, v: &V) -> Outcome {
    for key in ["enabled", "shareRecovery"] {
        if let Some(value) = v[key].as_bool() {
            s["coach"][key] = json!(value)
        }
    }
    if s["coach"]["enabled"] != true {
        s["coach"]["shareRecovery"] = json!(false)
    }
    Ok(s["coach"].clone())
}

pub fn chat(s: &mut V, v: &V) -> Outcome {
    if s["coach"]["enabled"] != true {
        return Err("Enable the demo coach in Settings first");
    }
    let input = text(&v["message"], 2000)?;
    let date = &v["date"];
    let session = rows(s, "sessions").iter().find(|x| x["date"] == *date);
    let sets: Vec<_> = rows(s, "sets")
        .iter()
        .filter(|r| r["removed"] != true && session.is_some_and(|x| x["id"] == r["sessionId"]))
        .collect();
    let reps: i64 = sets.iter().filter_map(|r| r["reps"].as_i64()).sum();
    let mut answer = format!(
        "Local demo: {} {} and {reps} {} logged for {}.",
        sets.len(),
        if sets.len() == 1 { "set" } else { "sets" },
        if reps == 1 { "rep" } else { "reps" },
        text(date, 10)?
    );
    if s["coach"]["shareRecovery"] == true
        && let Some(reading) = rows(s, "recovery").iter().find(|r| r["day"] == *date)
    {
        answer += &format!(" Synthetic readiness: {}.", reading["readinessScore"]);
    }
    let mut proposals = vec![];
    if ["shorter", "less time", "one less", "fewer", "reduce"]
        .iter()
        .any(|k| input.to_lowercase().contains(k))
    {
        if let Some(session) =
            session.filter(|x| x["completedAt"].is_null() && x["routineDayId"] == v["routineDayId"])
        {
            let day = &s["days"][day_index(s, &session["routineDayId"])?];
            let suggestion = rows(day, "items").iter().rev().find(|i| {
                let count = sets.iter().filter(|r| *slot(r) == i["exerciseId"]).count() as i64;
                i["targetSets"].as_i64().unwrap() > count.max(1)
                    && !session["overrides"].as_array().is_some_and(|o| {
                        o.iter()
                            .any(|a| a["prescribedExerciseId"] == i["exerciseId"])
                    })
            });
            if let Some(item) = suggestion {
                let name = &rows(s, "exercises")
                    .iter()
                    .find(|e| e["id"] == item["exerciseId"])
                    .unwrap()["name"];
                let mut proposal = json!({"status":"pending","sessionId":session["id"],"version":day["version"],
                  "prescribedExerciseId":item["exerciseId"],"prescribedName":name,"change":{"targetSets":item["targetSets"].as_i64().unwrap()-1},
                  "exerciseName":null,"reason":"You asked for a shorter session. Remove one unlogged set today.","createdAt":v["stamp"]});
                proposal["id"] = json!(next(s));
                proposals.push(proposal);
                answer += " Review the change below. Your logged sets will stay intact.";
            } else {
                answer += " No remaining slot qualifies for a reduction."
            }
        } else {
            answer += " Start an open session before asking for changes."
        }
    } else {
        answer += " Ask for a shorter workout to try a change."
    }
    for (role, msg, cards) in [("athlete", input, vec![]), ("coach", &answer, proposals)] {
        let line = json!({"date":date,"role":role,"text":msg,"createdAt":v["stamp"],"id":next(s),"proposals":cards});
        list(s, "messages").push(line)
    }
    Ok(rows(s, "messages").last().unwrap().clone())
}

pub fn proposal(s: &mut V, v: &V) -> Outcome {
    let i = rows(s, "messages")
        .iter()
        .position(|m| m["proposals"][0]["id"] == v["id"] && v["id"].is_number())
        .ok_or("No matching proposal")?;
    let p = &s["messages"][i]["proposals"][0];
    if p["status"] != "pending" {
        return Err("Already decided");
    }
    match v["action"].as_str() {
        Some("dismiss") => {}
        Some("apply") => {
            if s["coach"]["enabled"] != true {
                return Err("Coach disabled");
            }
            let j = rows(s, "sessions")
                .iter()
                .position(|x| x["id"] == p["sessionId"] && x["completedAt"].is_null())
                .ok_or("Session closed")?;
            let session = &s["sessions"][j];
            let day = &s["days"][day_index(s, &session["routineDayId"])?];
            let id = &p["prescribedExerciseId"];
            let item = rows(day, "items")
                .iter()
                .find(|r| r["exerciseId"] == *id)
                .ok_or("Routine changed")?;
            let sets: Vec<_> = rows(s, "sets")
                .iter()
                .filter(|r| {
                    r["removed"] != true && r["sessionId"] == session["id"] && slot(r) == id
                })
                .collect();
            if p["version"] != day["version"]
                || session["overrides"]
                    .as_array()
                    .is_some_and(|o| o.iter().any(|a| a["prescribedExerciseId"] == *id))
            {
                return Err("That exercise has already changed");
            }
            let target = number(&p["change"]["targetSets"], 1, 10)?;
            if target < sets.len() as i64 {
                return Err("Already logged more sets");
            }
            let data = json!({"prescribedExerciseId":id,"exerciseId":sets.last().map_or(id,|r|&r["exerciseId"]),
              "targetSets":target,"targetRepsMin":item["targetRepsMin"],"targetRepsMax":item["targetRepsMax"],
              "targetWeightKg":item["targetWeight"],"afterSetId":0});
            let change = json!({"id":p["id"],"actor":"coach","action":"adjust","createdAt":v["stamp"],"reason":p["reason"],"prescribedExerciseId":id});
            let session = &mut s["sessions"][j];
            list(session, "overrides").push(data);
            list(session, "changes").push(change);
        }
        _ => return Err("Choose apply or dismiss"),
    }
    let p = &mut s["messages"][i]["proposals"][0];
    p["status"] = json!(if v["action"] == "apply" {
        "applied"
    } else {
        "dismissed"
    });
    Ok(json!({"ok":true,"proposal":p}))
}

pub fn undo(s: &mut V, v: &V) -> Outcome {
    if v["action"] != "undo"
        || v["expectedRevision"]
            .as_str()
            .and_then(|r| r.parse::<u64>().ok())
            != s["revision"].as_u64()
    {
        return Err("Reload the session before undoing");
    }
    let change_id = next(s);
    let session = list(s, "sessions")
        .iter_mut()
        .find(|x| x["id"] == v["sessionId"] && x["completedAt"].is_null())
        .ok_or("Session closed")?;
    let id = &v["prescribedExerciseId"];
    let last = rows(session, "changes")
        .iter()
        .rev()
        .find(|c| c["prescribedExerciseId"] == *id)
        .ok_or("No change")?;
    if last["id"] != v["changeId"] || last["action"] == "undo" {
        return Err("Change superseded");
    }
    list(session, "overrides").retain(|r| r["prescribedExerciseId"] != *id);
    list(session,"changes").push(json!({"id":change_id,"action":"undo","actor":"athlete","createdAt":v["stamp"],"prescribedExerciseId":id,"reason":"Change undone"}));
    Ok(json!({"ok":true}))
}
