//! The PrismStatistics desktop app: a window around the React interface, with one door to the engine.
//!
//! The interface calls `invoke('call', { cmd, args })`; this hands it to the same command layer that `prism serve`
//! and the tests use (crates/prism-api), so what ships is what was tested. Nothing here decides anything.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::sync::Mutex;

mod prism_apps;
mod reliability_app;
mod updates;

use prism_api::Session;
use serde_json::Value;
use tauri::{Manager, RunEvent, State};

struct Engine(Mutex<Session>);

/// A project the system asked the program to open (macOS sends a file opened from Finder as an event, not as an
/// argument), held until the window asks for it.
#[derive(Default)]
struct Opened(Mutex<Option<String>>);

/// Runs one engine command. Async so a long analysis never freezes the window. The `update.` commands are the window's
/// own (Help › Check for Updates, see `updates.rs`) and never reach the engine, which makes no network connection.
#[tauri::command]
async fn call(app: tauri::AppHandle, cmd: String, args: Option<Value>, engine: State<'_, Engine>) -> Result<Value, String> {
    if let Some(what) = cmd.strip_prefix("update.") {
        let feed = updates::Feed::built_in();
        let back = updates::Feed::rollback();
        let term = updates::Feed::teaching();
        return match what {
            "state" => Ok(updates::state(&app, &feed, &back)),
            "teaching_check" => updates::teaching(&app, &term, false, || {}).await,
            "teaching_install" => {
                let handle = app.clone();
                updates::teaching(&app, &term, true, move || autosave(&handle)).await
            }
            "advisories" | "advisories_file" => advisories(what, args.unwrap_or(Value::Null), &engine).await,
            "rollback_check" => updates::rollback(&app, &back, false, || {}).await,
            "rollback" => {
                let handle = app.clone();
                updates::rollback(&app, &back, true, move || autosave(&handle)).await
            }
            "check" => updates::check(&app, &feed).await,
            "install" => {
                let handle = app.clone();
                // Unsaved work is copied to the recovery folder before the installer replaces the program.
                updates::install(&app, &feed, move || autosave(&handle)).await
            }
            other => Err(format!("There is no command update.{other}.")),
        };
    }
    let args = args.unwrap_or(Value::Null);
    // Progress and Cancel answer at once, without waiting for the analysis that holds the engine.
    if let Some(answer) = prism_api::recovery::job_command(&cmd, &args) {
        return answer;
    }
    if cmd == "ai_draft" {
        return ai_draft(args, &engine).await;
    }
    // The agreement analyses hand their ratings to Prism Reliability.
    if cmd == "reliability.open" {
        let ratings = engine.0.lock().unwrap_or_else(|e| e.into_inner()).handle("reliability_data", args)?;
        let program = reliability_app::find().ok_or("Prism Reliability isn't on this computer any more.")?;
        reliability_app::open(&program, ratings.to_string().into_bytes()).map_err(|e| format!("Prism Reliability couldn't be started: {e}"))?;
        return Ok(Value::Null);
    }
    // The other Prism apps: which ones can be had on this kind of computer, and whether each is here. A button starts one, or
    // opens the place to get it, and `did` says which.
    if cmd == "apps.state" {
        let apps: Vec<Value> = prism_apps::APPS.iter().filter_map(|a| prism_apps::app(a.id)).map(|a| serde_json::json!({ "id": a.id, "found": prism_apps::find(a).is_some() })).collect();
        return Ok(Value::Array(apps));
    }
    if cmd == "apps.open" {
        let app = args["id"].as_str().and_then(prism_apps::app).ok_or("There is no such Prism app for this computer.")?;
        return Ok(serde_json::json!({ "did": prism_apps::open(app)?.code() }));
    }
    // Commands catch their own failures (Session::handle), so a poisoned lock still holds a usable session.
    let mut session = engine.0.lock().unwrap_or_else(|e| e.into_inner());
    session.handle(&cmd, args)
}

/// Help › Numerical Advisories: the list from the newest release (`advisories`) or a copy saved beside its `.sig`
/// (`advisories_file`, { path }), each checked against the update key before the engine reads it.
async fn advisories(what: &str, args: Value, engine: &State<'_, Engine>) -> Result<Value, String> {
    let pubkey = updates::Feed::built_in().pubkey;
    if pubkey.trim().is_empty() {
        return Err("This copy of PrismStatistics has no key to check advisories with.".into());
    }
    let (bytes, sig, source) = if what == "advisories_file" {
        let path = std::path::PathBuf::from(args["path"].as_str().ok_or("Choose the advisories file.")?);
        let mut sig_path = path.clone().into_os_string();
        sig_path.push(".sig");
        let bytes = std::fs::read(&path).map_err(|e| format!("The file couldn't be read: {e}"))?;
        let sig = std::fs::read_to_string(&sig_path).map_err(|_| "Its signature, the .sig file saved beside it, wasn't found; download both from the releases page.".to_string())?;
        (bytes, sig, path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default())
    } else {
        let url = updates::ADVISORIES.to_string();
        tauri::async_runtime::spawn_blocking(move || -> Result<(Vec<u8>, String, String), String> {
            let bytes = prism_api::download_advisories(&url)?;
            let sig = String::from_utf8(prism_api::download_advisories(&format!("{url}.sig"))?).map_err(|_| "The signature can't be read.".to_string())?;
            Ok((bytes, sig, "the newest release".into()))
        })
        .await
        .map_err(|e| e.to_string())??
    };
    updates::advisories_checked(&bytes, &sig, &pubkey)?;
    let text = String::from_utf8(bytes).map_err(|_| "The advisories file isn't text.".to_string())?;
    engine.0.lock().unwrap_or_else(|e| e.into_inner()).handle("advisories_load", serde_json::json!({ "text": text, "verified": true, "source": source }))
}

/// An AI draft takes from seconds to a minute, so the model writes without holding the engine: the rest of the window keeps
/// working meanwhile. Only the first and last steps (fast) take the lock.
async fn ai_draft(args: Value, engine: &State<'_, Engine>) -> Result<Value, String> {
    let input = engine.0.lock().unwrap_or_else(|e| e.into_inner()).handle("ai_input", args.clone())?;
    let for_model = input.clone();
    let written = tauri::async_runtime::spawn_blocking(move || prism_api::ai_write(&for_model)).await.map_err(|e| e.to_string())??;
    let store = serde_json::json!({ "id": args["id"], "input": input, "raw": written["raw"], "seconds": written["seconds"] });
    engine.0.lock().unwrap_or_else(|e| e.into_inner()).handle("ai_store", store)
}

/// The project file PrismStatistics was started with (double-clicking a .pstat file in File Explorer, or opening one from
/// Finder), if any.
#[tauri::command]
fn opened_with(opened: State<'_, Opened>) -> Option<String> {
    if let Some(p) = opened.0.lock().unwrap_or_else(|e| e.into_inner()).take() {
        return Some(p);
    }
    std::env::args_os().skip(1).map(std::path::PathBuf::from).find(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pstat")) && p.is_file()).map(|p| p.to_string_lossy().into_owned())
}

fn main() {
    // An AI assistant starts PrismStatistics.exe --mcp: answer it over standard input and output, with no window.
    if std::env::args().skip(1).any(|a| a == "--mcp") {
        if let Err(e) = prism_api::mcp::serve_stdio() {
            eprintln!("PrismStatistics: {e}");
            std::process::exit(1);
        }
        return;
    }
    // prismstatistics-app.exe run script.pscript ...: the batch runner, printing to the terminal it was started from.
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("run") {
        attach_console();
        if let Err(e) = prism_api::script::batch(&args[1..]) {
            eprintln!("PrismStatistics: {e}");
            // 2: a workflow's input hasn't the expected shape; 3: a command failed; 1: anything else (REP-03).
            std::process::exit(i32::from(e.code));
        }
        return;
    }
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            // Unsaved work is copied to the app's own data folder every half minute, for recovery after a crash.
            let session = match app.path().app_local_data_dir() {
                Ok(dir) => Session::with_recovery(dir.join("recovery")),
                Err(_) => Session::new(),
            };
            app.manage(Engine(Mutex::new(session)));
            app.manage(Opened::default());
            let handle = app.handle().clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(std::time::Duration::from_secs(30));
                autosave(&handle);
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![call, opened_with])
        .build(tauri::generate_context!())
        .expect("the PrismStatistics window could not start");
    app.run(|handle, event| {
        // On the way out, bring the recovery copy up to date: removed when everything was saved, kept when it wasn't,
        // so work closed without saving can still be recovered at the next start.
        if let RunEvent::Exit = event {
            autosave(handle);
        }
        // macOS: a .pstat file opened from Finder, at start-up or while the program runs.
        #[cfg(target_os = "macos")]
        if let RunEvent::Opened { urls } = &event {
            use tauri::Emitter;
            for path in urls.iter().filter_map(|u| u.to_file_path().ok()).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pstat"))) {
                let path = path.to_string_lossy().into_owned();
                if let Some(opened) = handle.try_state::<Opened>() {
                    *opened.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(path.clone());
                }
                let _ = handle.emit("open-project", path);
            }
        }
    });
}

fn autosave(handle: &tauri::AppHandle) {
    if let Some(engine) = handle.try_state::<Engine>() {
        let mut session = engine.0.lock().unwrap_or_else(|e| e.into_inner());
        let _ = session.handle("autosave", Value::Null);
    }
}

/// A windowed program has no console of its own; borrow the one it was started from so the batch runner's output shows.
#[cfg(windows)]
fn attach_console() {
    extern "system" {
        fn AttachConsole(process: u32) -> i32;
    }
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    // SAFETY: AttachConsole takes a process id and has no other preconditions; failure (no parent console) is harmless.
    unsafe {
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

#[cfg(not(windows))]
fn attach_console() {}
