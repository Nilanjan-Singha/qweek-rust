# Qweek (Rust / Tauri v2)

A fast, offline, native desktop build of **Qweek** (calm weekly planner + calendar + focus timer) powered by **Tauri v2 + Rust** and **Vite + React 19 + Tailwind CSS v4** — with zero Next.js server, zero Electron, and zero cloud requirement.

## Why It's Fast & Lightweight
- **Zero Electron / Zero Node.js server:** Runs on Windows WebView2 + a compact Rust binary (~8–12 MB installer).
- **100% Offline-First:** Saves data atomically via Rust to `%APPDATA%\Qweek\qweek-data.json` with an automatic `.bak.json` backup.
- **No Local Build Tools Needed:** Push to GitHub and GitHub Actions compiles the Windows `.exe` + NSIS installer automatically.

## Setup & Cloud Build
1. Create an empty GitHub repository (e.g. `qweek-rust`) at [github.com/new](https://github.com/new).
2. Push this project:
   ```powershell
   cd d:\antigravity-projects\qweek-rust
   git remote add origin https://github.com/<YOUR_USERNAME>/qweek-rust.git
   git push -u origin main
   ```
3. Go to the **Actions** tab → click the **Build Qweek (Tauri v2 + Rust)** run → download **`Qweek-Rust-Windows`** from **Artifacts**.

> Your original Next.js project at `d:\antigravity-projects\qweek` was left untouched.
