# RepOS

A workout planner and training log built with Rust, WebAssembly and PostgreSQL.
Plan a week, record sets, swap exercises mid-session and review your progress.

[Hosted RepOS](https://gym.zichengalexzhao.com) · The hosted app requires an authorized Google account. Anyone can run the local demo below.

<p>
  <img src="screens/plan.png" width="30%" alt="Sample training calendar">
  <img src="screens/train.png" width="30%" alt="Full body workout with three exercises">
  <img src="screens/progress.png" width="30%" alt="Demo progress chart and personal records">
</p>

## Try a workout

On macOS or Linux, install Rust via rustup, PostgreSQL 18 command-line tools
(including initdb and pg_ctl), Bash, gzip and curl. Run as a regular user.
Rustup reads the pinned toolchain and Wasm target from rust-toolchain.toml.

```sh
git clone https://github.com/zichengalexzhao/RepOS-public.git
cd RepOS-public
ops/build
ops/review
```

Open [the local app](http://127.0.0.1:3783). Try starting a session,
logging a set, refreshing the page and undoing the set. Open Plan to edit
a routine or Progress to see the sample history. Press Ctrl+C to stop.

## What runs locally

- The Rust UI in `ui/src` renders the workout screens in WebAssembly.
  `ui/browser.js` handles browser events, storage and requests.
- The Axum server in `src/bin/review.rs` listens on loopback.
  `src/review` contains the fictional athlete, training state and demo coach.
- A local PostgreSQL cluster stores demo changes in `.tools/review-data`
  across restarts. The launcher uses a private Unix socket.

This is a single-user demo. Use fictional data only. Authentication,
recovery readings and coaching are simulated. No cloud account or API
key is needed. Do not expose this server to the internet. The hosted
deployment, live integrations and private data are excluded.

## Test

After building, stop the demo first. The API and browser tests each
start a disposable database. They need Node.js 22 or later. For the
browser test also install Playwright and Chromium.

```sh
cargo test --locked --manifest-path ui/Cargo.toml
ops/review api
npm install --no-save --package-lock=false playwright
npx playwright install chromium
ops/review test
```

## Project notes

This is a curated public snapshot. Updates are reviewed before publication.
The included Archivo and Hanken Grotesk fonts have their own OFL notices
in `src/train/fonts`. The [Tailwind CSS notice](third-party/tailwindcss/LICENSE.txt)
applies only to Tailwind CSS.
