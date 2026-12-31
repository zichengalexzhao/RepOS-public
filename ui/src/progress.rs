use super::*;
use std::collections::HashSet;
impl App {
    pub fn progress(&self) -> String {
        let today = Date::parse(self.today()).unwrap();
        let start = today.shift(-(((today.wd() + 6) % 7) as i32) - 35);
        let mut vol = [0f64; 6];
        let mut prs: Vec<(&V, Date)> = Vec::new();
        let mut sessions: Vec<_> = self.list("sessions").iter().collect();
        sessions.sort_by_key(|a| s(&a["date"]));
        let mut cards = vec![];
        for session in sessions {
            let d = Date::parse(s(&session["date"])).unwrap();
            let sets = self.sets(&session["id"]);
            if sets.is_empty() {
                continue;
            }
            let mut lifts = HashSet::new();
            for &r in &sets {
                lifts.insert(n(&r["exerciseId"]));
                if !r["weightKg"].is_number() {
                    continue;
                }
                let kg = f(&r["weightKg"]);
                if let Some(pr) = prs
                    .iter_mut()
                    .find(|(v, _)| v["exerciseId"] == r["exerciseId"])
                {
                    if kg > f(&pr.0["weightKg"]) {
                        *pr = (r, d)
                    }
                } else {
                    prs.push((r, d))
                }
                if let Some(idx) =
                    (0..6).find(|i| d >= start.shift(i * 7) && d < start.shift(i * 7 + 7))
                {
                    vol[idx as usize] += kg * f(&r["reps"])
                }
            }
            let duration = n(&session["completedAt"]) - n(&session["startedAt"]);
            cards.push(tpl(html!("recent"),&fields!{"mon":d.short()[..3].to_uppercase(),"num":d.2,"label":format!("{} Day",val(&self.find("days",&session["routineDayId"])["label"])),"details":format!("{}<!----> · <!---->{}",plural(lifts.len(),"exercise").replace(' ',"<!----> <!---->"),plural(sets.len(),"set").replace(' ',"<!----> <!---->")),"time":if duration<=0{"-".into()}else{format!("{} min",((duration+30000)/60000).max(1))}}));
        }
        let mut records = String::new();
        prs.sort_by(|a, b| f(&b.0["weightKg"]).total_cmp(&f(&a.0["weightKg"])));
        for (r, d) in prs.iter().take(5) {
            let diff = (0..3650).find(|i| today.shift(-i) <= *d).unwrap_or(3650);
            let age = match diff {
                0 => "today".into(),
                1 => "yesterday".into(),
                2..=6 => format!("{diff} days ago"),
                _ => format!("{} ago", plural(diff as usize / 7, "week")),
            };
            records += &tpl(
                html!("record"),
                &fields! {"lift":val(&self.lift(&r["exerciseId"])["name"]),"age":age,"weight":format!("{}<!----> <!---->{}",self.load(&r["weightKg"]),self.unit())},
            );
        }
        let mut bars = String::new();
        for (i, v) in vol.iter().enumerate() {
            let d = start.shift(i as i32 * 7);
            let h = 28. + 72. * v / vol.iter().copied().fold(1., f64::max);
            let (bar, text) = if i == 5 {
                ("bg-accent-mark", "font-bold text-ink-2")
            } else {
                ("bg-chart-muted", "text-ink-3")
            };
            bars += &format!(
                "<div class='flex h-full flex-1 flex-col items-center justify-end gap-2'><div class='w-full rounded-t-[7px] rounded-b-[3px] {bar}' style='height:{h}%'></div><div class='text-label tabular-nums {text}'>{}/{}</div></div>",
                d.1, d.2
            )
        }
        let mut bw: Vec<_> = self.list("bodyweight").iter().collect();
        bw.sort_by_key(|x| s(&x["date"]));
        let bw = &bw[bw.len().saturating_sub(12)..];
        let values: Vec<_> = bw
            .iter()
            .map(|x| f(&x["weightKg"]) * self.factor())
            .collect();
        let high = values.iter().copied().fold(0., f64::max);
        let low = values.iter().copied().fold(high, f64::min);
        let y = |v: f64| 14. + 112. * (1. - (v - low + 0.5) / (high - low + 1.));
        let mut line = String::new();
        let mut dots = String::new();
        for (i, &v) in values.iter().enumerate() {
            let x = 14. + i as f64 * 572. / (values.len() - 1).max(1) as f64;
            let size = if i + 1 == values.len() {
                "h-3.5 w-3.5"
            } else {
                "h-2.5 w-2.5"
            };
            line += &format!("{}{x:.1} {:.1}", if i == 0 { "M" } else { " L" }, y(v));
            dots += &format!(
                "<span class='absolute -translate-x-1/2 -translate-y-1/2 rounded-full border-2 border-card bg-accent-mark {size}' style='left:{}%;top:{}%'></span>",
                x / 6.,
                y(v) / 1.4
            )
        }
        let latest = *values.last().unwrap_or(&0.);
        let delta = latest - values.first().unwrap_or(&0.);
        let label = |r: Option<&&V>| {
            r.and_then(|x| Date::parse(s(&x["date"])))
                .map(Date::short)
                .unwrap_or_default()
        };
        tpl(
            html!("progress"),
            &fields! {"records":records,"recent":cards.into_iter().rev().take(8).collect::<String>(),"bars":bars,"volume":(vol[5]*self.factor()).round(),"unit":self.unit(),"high":round(high),"low":round(low),"latest":round(latest),"highy":y(high),"lowy":y(low),"highpct":y(high)/1.4,"lowpct":y(low)/1.4,"delta":format!("{} {} {}",if delta<0.{"↓"}else{"↑"},round(delta.abs()),self.unit()),"description":format!("Bodyweight, {} entries",values.len()),"line":line,"dots":dots,"from":label(bw.first()),"to":label(bw.last())},
        )
    }
}
