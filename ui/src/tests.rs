use super::*;

#[test]
fn revoked_connections_in_old_snapshots_are_hidden() {
    let mut app = App {
        env: json!({"path":"/settings/trainer"}),
        data: json!({"connections":[
            {"id":1,"name":"Old assistant","revokedAt":"2026-12-30"},
            {"id":2,"name":"Current assistant","revokedAt":null}
        ]}),
        ..App::default()
    };
    let html = app.form();
    assert!(html.contains("Current assistant"));
    assert!(!html.contains("Old assistant"));
    assert!(!html.contains("Removed"));
    app.data["connections"].as_array_mut().unwrap().pop();
    assert!(app.form().contains("No connections yet."));
}

#[test]
fn month_boundaries_and_calendar_dates() {
    for (before, after) in [
        ("2024-02-28", "2024-02-29"),
        ("2026-12-31", "2027-01-01"),
        ("2026-03-08", "2026-03-09"),
        ("2026-11-01", "2026-11-02"),
    ] {
        let d = Date::parse(before).unwrap();
        assert_eq!(d.shift(1).iso(), after);
        assert_eq!(d.shift(1).shift(-1), d);
        assert_eq!(d.shift(1).wd(), (d.wd() + 1) % 7)
    }
    assert!(Date::parse("2025-02-29").is_none());
}
#[test]
fn user_text_is_not_a_template() {
    assert_eq!(
        tpl(
            "{name}",
            &fields! {"name":esc("<sample>{other}"),"other":"text"}
        ),
        "&lt;sample&gt;{other}"
    );
}
#[test]
fn slot_history_follows_actual_lift() {
    let mut app = App {
        env: json!({"today":"2026-12-29"}),
        data: json!({"profile":{"units":"kg"},"sessions":[{"id":1,"date":"2026-12-22"}],"sets":[{"sessionId":1,"exerciseId":2,"reps":9,"weightKg":12.5}]}),
        ..App::default()
    };
    let item = json!({"exerciseId":1,"targetWeight":20,"targetRepsMax":10,"targetSets":3});
    assert_eq!(app.values(&item, 0), (20., 10));
    app.ui = json!({"swap0":2});
    assert_eq!(app.values(&item, 0), (12.5, 9));
    app.ui = json!({"swap0":3});
    assert_eq!(app.values(&item, 0), (0., 10));
}
#[test]
fn inherited_rest_round_trip() {
    let mut app = App {
        edit: json!({"items":[{"rest":null}]}),
        ..App::default()
    };
    app.action_for_test("rest+");
    assert_eq!(app.edit["items"][0]["rest"], 105);
    app.action_for_test("rest-");
    assert!(app.edit["items"][0]["rest"].is_null())
}
impl App {
    fn action_for_test(&mut self, cmd: &str) {
        self.env = json!({"path":"/plan/edit/1"});
        self.action(cmd, 0);
    }
}
#[test]
fn compare_reference_plans() {
    let Ok(path) = std::env::var("REFIT_CASES") else {
        let plan = App {
            data: json!({"profile":{"daysPerWeek":3,"sessionMinutes":45,"goal":"general"}}),
            ..App::default()
        }
        .spec();
        assert_eq!(rows(&plan["week"]).len(), 3);
        return;
    };
    let cases: V = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(rows(&cases).len(), 288);
    let mut errors = vec![];
    for (index, case) in rows(&cases).iter().enumerate() {
        let plan = App {
            data: case.clone(),
            ..App::default()
        }
        .spec();
        let mut week = vec![];
        for day in rows(&plan["week"]) {
            let lifts: Vec<_> = rows(&day["exercises"])
                .iter()
                .map(|e| {
                    json!([
                        e["name"],
                        e["sets"],
                        e["repsMin"],
                        e["repsMax"],
                        e["restSeconds"],
                        e["rir"]
                    ])
                })
                .collect();
            week.push(json!([day["label"], day["weekday"], lifts]))
        }
        if case["week"] != V::Array(week) {
            errors.push(index)
        }
    }
    assert!(
        errors.is_empty(),
        "Mismatch in {} cases {:?}",
        errors.len(),
        errors
    );
}

#[test]
fn plan_requires_host_approval() {
    let mut app = App {
        data: json!({"coach":{"available":false,"planEnabled":false}}),
        ..App::default()
    };
    let page = app.ai();
    assert!(!page.contains("Continue with ChatGPT"));
    assert!(!page.contains("Subscription ↗"));
    assert_eq!(page.matches("Choose model").count(), 4);
    app.data["coach"]["planEnabled"] = json!(true);
    assert!(app.ai().contains("Continue with ChatGPT"));
    app.data["coach"]["provider"] = json!("Claude");
    assert!(!app.ai().contains("Continue with ChatGPT"));
}
