// Local review only. No external database URLs, proxy forwarding or secrets.
#[path = "../review/state.rs"]
mod state;
use axum::{
    Json, Router,
    extract::{Query, Request, State},
    http::{Method, StatusCode},
    middleware::{self, Next},
    response::{Html, IntoResponse, Response},
    routing::get,
};
use serde_json::{Value as V, json};
use sqlx::{
    PgPool,
    postgres::{PgConnectOptions, PgPoolOptions},
};
use std::{
    collections::HashMap,
    time::{SystemTime, UNIX_EPOCH},
};
const ADDRESS: &str = "127.0.0.1:3783";
type Error = (StatusCode, Json<V>);
type Result<T> = std::result::Result<T, Error>;
fn err(message: &str) -> Error {
    (StatusCode::BAD_REQUEST, Json(json!({"error":message})))
}
fn db(_: sqlx::Error) -> Error {
    (
        StatusCode::SERVICE_UNAVAILABLE,
        Json(json!({"error":"Local review storage unavailable"})),
    )
}
fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}
async fn local(req: Request, next: Next) -> Response {
    let headers = req.headers();
    if headers.get("host").and_then(|h| h.to_str().ok()) != Some(ADDRESS)
        || (req.method() != Method::GET
            && headers.get("origin").and_then(|h| h.to_str().ok())
                != Some(format!("http://{ADDRESS}").as_str()))
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    let mut response = next.run(req).await;
    response
        .headers_mut()
        .insert("cache-control", "no-store".parse().unwrap());
    response.headers_mut().insert("content-security-policy","default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'".parse().unwrap());
    response
}

const READ: &str = "SELECT payload::text FROM review_store WHERE id=1";
async fn read(pool: &PgPool) -> Result<V> {
    let value: String = sqlx::query_scalar(READ).fetch_one(pool).await.map_err(db)?;
    serde_json::from_str(&value).map_err(|_| err("Invalid preview state"))
}
async fn change(pool: &PgPool, mut command: V) -> Result<V> {
    let mut tx = pool.begin().await.map_err(db)?;
    let raw: String =
        sqlx::query_scalar("SELECT payload::text FROM review_store WHERE id=1 FOR UPDATE")
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
    let mut data: V = serde_json::from_str(&raw).map_err(|_| err("Invalid preview state"))?;
    if matches!(
        command["op"].as_str(),
        Some("start" | "discard" | "note" | "bodyweight" | "chat")
    ) {
        let date = command["date"]
            .as_str()
            .ok_or_else(|| err("Date required"))?;
        let canonical: String = sqlx::query_scalar("SELECT to_char($1::text::date,'YYYY-MM-DD')")
            .bind(date)
            .fetch_one(&mut *tx)
            .await
            .map_err(|_| err("Invalid date"))?;
        if canonical != date {
            return Err(err("Invalid calendar date"));
        }
    }
    let stamp: String = sqlx::query_scalar(
        "SELECT to_char(now() AT TIME ZONE 'UTC','YYYY-MM-DD\"T\"HH24:MI:SS.MS\"Z\"')",
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(db)?;
    if !command.is_object() {
        return Err(err("Expected a command"));
    }
    if command["op"] == "connect" {
        let expires: String = sqlx::query_scalar(
            "SELECT to_char((now()+interval '90 days') AT TIME ZONE 'UTC','YYYY-MM-DD')",
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        command["expires"] = json!(expires);
    }
    command["stamp"] = json!(stamp);
    let result = state::apply(&mut data, &command, now()).map_err(err)?;
    data["revision"] = json!(data["revision"].as_i64().unwrap() + 1);
    sqlx::query("UPDATE review_store SET payload=$1::text::jsonb WHERE id=1")
        .bind(data.to_string())
        .execute(&mut *tx)
        .await
        .map_err(db)?;
    tx.commit().await.map_err(db)?;
    Ok(result)
}
async fn live(
    State(pool): State<PgPool>,
    Query(q): Query<HashMap<String, String>>,
) -> Result<Json<V>> {
    let d = read(&pool).await?;
    let session = d["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| match q.get("sessionId") {
            Some(id) => s["id"].as_u64() == id.parse::<u64>().ok(),
            None => s["date"].as_str() == q.get("date").map(String::as_str),
        });
    let Some(s) = session else {
        if q.contains_key("sessionId") {
            return Err((StatusCode::NOT_FOUND, Json(json!({"session":null}))));
        }
        return Ok(Json(json!({"session":null})));
    };
    let mut sets = vec![];
    for set in d["sets"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["sessionId"] == s["id"] && r["removed"] != true)
    {
        let mut row = set.clone();
        row["actualReps"] = set["reps"].clone();
        row["weight"] = set["weightKg"].clone();
        sets.push(row);
    }
    Ok(Json(
        json!({"session":s,"sets":sets,"revision":d["revision"].to_string(),"overrides":s["overrides"],"changes":s["changes"]}),
    ))
}

async fn command<const OP: u8>(
    State(pool): State<PgPool>,
    Json(mut v): Json<V>,
) -> Result<Response> {
    if !v.is_object() {
        return Err(err("Expected an object"));
    }
    v["op"] = json!(["coach", "chat", "proposal", "reverse", "connect", "revoke"][OP as usize]);
    let result = change(&pool, v).await?;
    if OP == 1 {
        let mut stream = String::new();
        for event in [
            json!({"type":"text","delta":result["text"]}),
            json!({"type":"done","message":result}),
        ] {
            stream.push_str(&format!("data: {event}\n\n"))
        }
        return Ok(([("content-type", "text/event-stream")], stream).into_response());
    }
    Ok(Json(result).into_response())
}
async fn thread(
    State(pool): State<PgPool>,
    Query(q): Query<HashMap<String, String>>,
) -> Result<Json<V>> {
    let s = read(&pool).await?;
    let messages: Vec<_> = s["messages"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| m["date"].as_str() == q.get("date").map(String::as_str))
        .collect();
    Ok(Json(
        json!({"enabled":s["coach"]["enabled"],"configured":true,"answering":null,"messages":messages}),
    ))
}

#[tokio::main]
async fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let socket = std::env::var("REPOS_REVIEW_SOCKET")?;
    let options = PgConnectOptions::new()
        .socket(socket)
        .username("demo")
        .database("repos_review");
    let pool = PgPoolOptions::new()
        .max_connections(4)
        .connect_with(options)
        .await?;
    sqlx::query("CREATE TABLE IF NOT EXISTS review_store(id int PRIMARY KEY CHECK(id=1),payload jsonb NOT NULL)").execute(&pool).await?;
    let dates:Vec<String>=sqlx::query_scalar("SELECT to_char((now() AT TIME ZONE 'America/Los_Angeles')::date-n,'YYYY-MM-DD') FROM generate_series(0,41) AS n ORDER BY n").fetch_all(&pool).await?;
    let weekday: i32 = sqlx::query_scalar(
        "SELECT extract(dow FROM now() AT TIME ZONE 'America/Los_Angeles')::int",
    )
    .fetch_one(&pool)
    .await?;
    let seed = state::seed(&dates, weekday as usize, now());
    sqlx::query("INSERT INTO review_store VALUES(1,$1::text::jsonb) ON CONFLICT DO NOTHING")
        .bind(seed.to_string())
        .execute(&pool)
        .await?;
    macro_rules! asset {
        ($path:literal,$mime:literal) => {
            get(async || ([("content-type", $mime)], &include_bytes!($path)[..]))
        };
        ($path:literal,$mime:literal,gzip) => {
            get(async || {
                (
                    [("content-type", $mime), ("content-encoding", "gzip")],
                    &include_bytes!($path)[..],
                )
            })
        };
    }
    let app = Router::new()
        .route("/ui.js", asset!("../../ui/browser.js", "text/javascript"))
        .route(
            "/ui.wasm",
            asset!("../../ui/target/ui.wasm.gz", "application/wasm", gzip),
        );
    let app = app
        .route(
            "/ui.css",
            asset!("../review/client.css.gz", "text/css", gzip),
        )
        .route("/fonts.css", asset!("../train/train.css", "text/css"))
        .route(
            "/archivo.woff2",
            asset!("../train/fonts/archivo.woff2", "font/woff2"),
        )
        .route(
            "/hanken.woff2",
            asset!("../train/fonts/hanken.woff2", "font/woff2"),
        )
        .route("/icon.svg", asset!("../train/icon.svg", "image/svg+xml"))
        .route("/health", get(async || "ok"))
        .route(
            "/api/preview",
            get(async |State(p): State<PgPool>| read(&p).await.map(Json)).post(
                async |State(p): State<PgPool>, Json(v): Json<V>| change(&p, v).await.map(Json),
            ),
        )
        .route("/api/trainer/session", get(live))
        .route(
            "/api/trainer/tokens",
            get(async |State(p): State<PgPool>| {
                read(&p).await.map(|d| Json(d["connections"].clone()))
            })
            .post(command::<4>)
            .delete(command::<5>),
        )
        .route(
            "/api/coach/settings",
            get(async |State(p): State<PgPool>| read(&p).await.map(|d| Json(d["coach"].clone())))
                .post(command::<0>),
        )
        .route("/api/coach/chat", get(thread).post(command::<1>))
        .route("/api/coach/proposals", axum::routing::post(command::<2>))
        .route("/api/trainer/commands", axum::routing::post(command::<3>))
        .fallback(get(async || Html(include_str!("../review/index.html"))))
        .layer(middleware::from_fn(local))
        .with_state(pool);
    let listener = tokio::net::TcpListener::bind(ADDRESS).await?;
    println!("RepOS synthetic review at http://{ADDRESS}");
    axum::serve(listener, app).await?;
    Ok(())
}
