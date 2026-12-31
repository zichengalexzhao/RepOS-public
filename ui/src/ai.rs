use super::*;

impl App {
    pub(super) fn selected_api(&self) -> Option<&'static AppChoice> {
        n(&self.ui["provider"])
            .checked_sub(1)
            .and_then(|i| OPTIONS.get(i as usize))
    }
    pub(super) fn ai(&self) -> String {
        let linked = s(&self.data["coach"]["provider"]);
        let (back, href, body) = if let Some(provider) = self.selected_api() {
            let api = provider.api;
            let active = linked == api;
            let selected = self.ui["model"].as_str().unwrap_or_else(|| {
                if active {
                    s(&self.data["coach"]["model"])
                } else {
                    provider.models[0].0
                }
            });
            let options = provider
                .models
                .iter()
                .map(|&(id, label)| {
                    let attr = if id == selected { " selected" } else { "" };
                    format!(r#"<option value="{id}"{attr}>{label}</option>"#)
                })
                .collect::<String>();
            let custom = !provider.models.iter().any(|&(id, _)| id == selected);
            let other = if custom { " selected" } else { "" };
            let custom_id = if custom { esc(selected) } else { String::new() };
            let credentials = if active {
                format!(
                    r#"<p class="text-sm text-ink-2">Using your connected {api} key. The new model applies to future questions. API prices vary by model.</p>
<button class="btn-primary" data-do="ai-model" data-once>Save model</button>"#
                )
            } else {
                format!(
                    r#"<label class="section-title" for="ai-key">Personal API key</label>
<input id="ai-key" type="password" autocomplete="off" spellcheck="false" autocapitalize="none" class="field h-11" maxlength="512" placeholder="Paste your {api} key">
<p class="text-sm text-ink-2">RepOS checks model access with {api} and keeps your key in memory for this sign-in only (up to 8 hours).</p>
<p class="text-sm text-ink-2">Coach sends your questions and workout details to {api}. API prices vary by model. Recovery sharing starts off.</p>
<button data-do="ai-link" class="btn-primary" data-once disabled>Connect and enable Coach</button>"#
                )
            };
            (
                "AI apps",
                "/settings/trainer",
                format!(
                    r#"<h1 class="mt-4 font-display text-3xl font-black tracking-tight">{api}</h1>
<section class="key-panel mt-6 flex flex-col gap-4 rounded-card border border-line bg-card p-4">
<label for="ai-model" class="section-title">Model</label>
<select class="field h-11" id="ai-model" name="model">{options}<option value="other"{other}>Other model ID</option></select>
<label class="custom-model text-sm">Model ID
<input name="modelId" value="{custom_id}" class="field h-11 mt-2" maxlength="96" placeholder="e.g. {}" autocomplete="off" autocapitalize="none" spellcheck="false">
<span class="text-xs text-ink-2">Use a text model that supports tools.</span></label>
{credentials}
<a class="btn-secondary" href="/settings/trainer">Cancel</a></section>"#,
                    provider.models[0].0
                ),
            )
        } else {
            let mut cards = String::new();
            for (i, option) in OPTIONS.iter().enumerate() {
                let AppChoice { api, models, color } = option;
                let active = linked == *api;
                let (status, action) = if active {
                    let id = s(&self.data["coach"]["model"]);
                    let label = esc(models.iter().find(|m| m.0 == id).map_or(id, |m| m.1));
                    (
                        format!(r#"<p class="text-xs text-ink-2">{label}</p>"#),
                        format!(
                            r#"<div class="ai-actions"><button class="btn-secondary" data-do="provider:{}" aria-label="Change {api} model">Change model</button><button class="btn-secondary" data-do="ai-remove" data-once aria-label="Disconnect {api} key">Disconnect</button></div>"#,
                            i + 1
                        ),
                    )
                } else {
                    (
                        String::new(),
                        format!(
                            r#"<button class="btn-secondary" data-do="provider:{}" aria-label="Choose {api} model">Choose model</button>"#,
                            i + 1
                        ),
                    )
                };
                cards += &format!(
                    r#"<section class="ai-option {}"><div class="ai-label"><span aria-hidden="true" class="ai-avatar" style="background:{color}">{}</span><div><h2 class="section-title">{api}</h2>{status}</div></div>{action}</section>"#,
                    if active { "connected" } else { "" },
                    &api[..1]
                );
            }
            let plan = if linked == "ChatGPT" {
                let label = if self.data["coach"]["planExpired"] == true {
                    "Access expired. Disconnect to sign in again."
                } else {
                    "Coach uses your plan allowance. No API key fallback."
                };
                format!(
                    r#"<section class="ai-option connected mt-4"><div><h2 class="section-title">ChatGPT connected</h2><p class="text-sm text-ink-2">{label}</p></div><button class="btn-secondary" data-do="ai-remove" data-once aria-label="Disconnect ChatGPT">Disconnect</button></section>"#
                )
            } else if !linked.is_empty() {
                format!(
                    r#"<p class="mt-4 text-sm text-ink-2">Using your {} key for this sign-in. Disconnect before switching to a plan. <a class="underline" href="/settings">Coach settings</a></p>"#,
                    esc(linked)
                )
            } else if self.data["coach"]["planEnabled"] == true {
                let warning = if self.env["query"]["plan"] == "failed" {
                    r#"<p role="alert" class="text-sm text-danger">Plan access wasn’t granted. No connection was made.</p>"#
                } else {
                    ""
                };
                format!(
                    r#"<section class="ai-option mt-4"><div><h2 class="section-title">ChatGPT plan</h2>
<p class="text-sm text-ink-2" style="max-width:58ch">Enable Coach with your plan allowance or authorized credits. Your questions and workout details go to OpenAI. Recovery sharing starts off.</p>{warning}</div>
<form method="post" action="/api/ai/chatgpt/start" data-plan><button class="btn-primary" type="submit">Continue with ChatGPT</button></form></section>"#
                )
            } else {
                r#"<p class="mt-2 text-sm text-ink-2">ChatGPT plan access is pending approval. Coach currently requires a personal API key.</p>"#.into()
            };
            (
                "Settings",
                "/settings",
                format!(
                    r#"<h1 class="mt-4 font-display text-3xl font-black tracking-tight">AI apps</h1>
{plan}<h2 class="section-title mt-6">Providers</h2>
<p class="mt-1 text-sm text-ink-2">Choose a model and connect your personal API key. API usage is billed separately from chat subscriptions.</p>
<div class="ai-grid">{cards}</div>"#
                ),
            )
        };
        format!(
            r#"<main class="relative flex min-h-0 flex-1 flex-col overflow-hidden"><div class="ai-page overflow-y-auto"><a class="-my-3 inline-flex min-h-11 items-center text-sm text-ink-2" href="{href}">‹ {back}</a>{body}</div></main>"#
        )
    }
}
pub(super) struct AppChoice {
    pub(super) api: &'static str,
    color: &'static str,
    models: &'static [(&'static str, &'static str)],
}
const OPTIONS: [AppChoice; 4] = [
    AppChoice {
        api: "OpenAI",
        color: "#a7e5ce",
        models: &[
            ("gpt-5-mini", "GPT-5 mini"),
            ("gpt-5.4-nano", "GPT-5.4 nano"),
            ("gpt-5.4-mini", "GPT-5.4 mini"),
            ("gpt-5.4", "GPT-5.4"),
        ],
    },
    AppChoice {
        api: "Claude",
        color: "#ffbc9d",
        models: &[
            ("claude-haiku-4-5", "Claude Haiku 4.5"),
            ("claude-sonnet-4-6", "Claude Sonnet 4.6"),
            ("claude-sonnet-5-6", "Claude Sonnet 5.6"),
        ],
    },
    AppChoice {
        api: "Gemini",
        color: "#bbceff",
        models: &[
            ("gemini-3.6-flash", "Gemini 3.6 Flash"),
            ("gemini-3.5-flash-lite", "Gemini 3.5 Flash-Lite"),
            ("gemini-3.8-flash", "Gemini 3.8 Flash"),
        ],
    },
    AppChoice {
        api: "Grok",
        color: "#dddbe4",
        models: &[("grok-4.7", "Grok 4.7")],
    },
];
