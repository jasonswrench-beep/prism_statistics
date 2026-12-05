//! Program updates (docs/UPDATES.md), the same design as Prism Reference Manager's.
//!
//! The feed is the public repository's release page: `latest.json` on the newest full release (GitHub's `latest` skips
//! pre-releases), and `previous.json` beside it for **Return to the previous version**, which accepts only an older
//! version. A check is made when the person presses **Check for updates** (Help › Check for Updates), or at most once a
//! day if they turned that on (off by default; the window keeps the setting and asks). It sends nothing but what any web
//! request sends: the program's version and the computer's kind. Installing is always a second step that needs the
//! person's go-ahead:
//! the download is checked against a signature made with the maintainer's update key (its public half is built into the
//! program) before anything runs, so a file that doesn't match is refused. The feed itself is not signed, so what it
//! announces is held to the signature: the file must have been signed under the announced version's name, and it is
//! fetched only from that version's own release. Unsaved work is copied to the recovery folder
//! first, so it is offered again after the update.
//!
//! While `PUBKEY` is empty the updater is "not set up" and cannot connect to anything (`tools/make-update-key.ps1` puts the
//! key in). The engine (prism-api) is not involved: the `update.` commands are the window's own, handled in `main.rs`.

use std::time::Duration;

use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Runtime};
use tauri_plugin_updater::{Update, UpdaterExt};

/// Where the newest version is announced: `latest.json` attached to the newest full release.
pub const ENDPOINT: &str = "https://github.com/jasonswrench-beep/prism_statistics/releases/latest/download/latest.json";
/// The release before it, for Return to the previous version: `previous.json` on the same release (the release process
/// copies the outgoing `latest.json` there). Signed with the same key.
pub const ROLLBACK_ENDPOINT: &str = "https://github.com/jasonswrench-beep/prism_statistics/releases/latest/download/previous.json";

/// Where installers are fetched from: each release's own files, `<DOWNLOADS>v<version>/<installer>`.
pub const DOWNLOADS: &str = "https://github.com/jasonswrench-beep/prism_statistics/releases/download/";

/// The teaching channel (TEACH-06): the release a course stays on for its term. The maintainer points the `teaching`
/// release's `latest.json` at that version and moves it only between terms; a copy on this channel is offered that
/// version, newer or older than its own, and nothing else.
pub const TEACHING_ENDPOINT: &str = "https://github.com/jasonswrench-beep/prism_statistics/releases/download/teaching/latest.json";

/// Numerical-defect advisories (T5-03), with the newest release, signed with the update key under the name
/// `advisories.json`.
pub const ADVISORIES: &str = "https://github.com/jasonswrench-beep/prism_statistics/releases/latest/download/advisories.json";

/// The public half of the update key (the text of the `.pub` file `tools/make-update-key.ps1` makes). Empty until that is
/// done, and then the updater is "not set up".
pub const PUBKEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDQ1OTQ5MDk1MjYxNjRFRkMKUldUOFRoWW1sWkNVUldGdnV6QUMzZUFCV3dBUWg1aUFHN2Vtd3Z5R3Q5L01MWGxaNGMxeTBnYWUK";

/// Where to look and what to trust. The tests make their own, pointed at a server on this computer.
#[derive(Clone, Debug)]
pub struct Feed {
    pub endpoint: String,
    pub pubkey: String,
    /// The start of the only addresses an installer is fetched from.
    pub downloads: String,
}

/// Debug builds only: PRISM_UPDATE_ENDPOINT, PRISM_ROLLBACK_ENDPOINT, PRISM_UPDATE_DOWNLOADS and PRISM_UPDATE_PUBKEY point
/// the program at a test feed (as Prism Reference Manager's PRM_ variables do). A release build always uses the built-in ones.
fn setting(name: &str, built_in: &str) -> String {
    #[cfg(debug_assertions)]
    if let Ok(v) = std::env::var(name) {
        return v;
    }
    let _ = name;
    built_in.to_string()
}

/// The Mac version never asks a feed: the feeds and their signed setups are for Windows, so on a Mac every feed is
/// "not set up" and nothing can connect. New Mac versions are on the releases page.
const MAC: bool = cfg!(target_os = "macos");

impl Feed {
    /// A feed that is not set up: no address and no key, so nothing is ever requested.
    fn none() -> Feed {
        Feed { endpoint: String::new(), pubkey: String::new(), downloads: String::new() }
    }

    pub fn built_in() -> Feed {
        if MAC {
            return Feed::none();
        }
        Feed { endpoint: setting("PRISM_UPDATE_ENDPOINT", ENDPOINT), pubkey: setting("PRISM_UPDATE_PUBKEY", PUBKEY), downloads: setting("PRISM_UPDATE_DOWNLOADS", DOWNLOADS) }
    }

    /// The feed for Return to the previous version.
    pub fn rollback() -> Feed {
        if MAC {
            return Feed::none();
        }
        Feed { endpoint: setting("PRISM_ROLLBACK_ENDPOINT", ROLLBACK_ENDPOINT), pubkey: setting("PRISM_UPDATE_PUBKEY", PUBKEY), downloads: setting("PRISM_UPDATE_DOWNLOADS", DOWNLOADS) }
    }

    /// The teaching channel's feed.
    pub fn teaching() -> Feed {
        if MAC {
            return Feed::none();
        }
        Feed { endpoint: setting("PRISM_TEACHING_ENDPOINT", TEACHING_ENDPOINT), pubkey: setting("PRISM_UPDATE_PUBKEY", PUBKEY), downloads: setting("PRISM_UPDATE_DOWNLOADS", DOWNLOADS) }
    }

    /// True when both the address and the key are present. Without them nothing is ever requested.
    pub fn is_set_up(&self) -> bool {
        !self.endpoint.trim().is_empty() && !self.pubkey.trim().is_empty()
    }

    /// The name of the computer that is asked, for saying so in the window.
    pub fn host(&self) -> String {
        tauri::Url::parse(&self.endpoint).ok().and_then(|u| u.host_str().map(str::to_string)).unwrap_or_default()
    }
}

const NOT_SET_UP: &str = if MAC {
    "The Mac version of PrismStatistics does not update itself yet. Download new versions from the project's releases page."
} else {
    "This copy of PrismStatistics is not set up to check for updates. Download new versions from the project's releases page."
};

/// What Help › Check for Updates shows before anything is asked: the version, who would be asked, and whether it can ask.
pub fn state<R: Runtime>(app: &AppHandle<R>, feed: &Feed, rollback: &Feed) -> Value {
    json!({
        "version": app.package_info().version.to_string(),
        "set_up": feed.is_set_up(),
        "host": feed.host(),
        "rollback": rollback.is_set_up(),
        "mac": MAC,
    })
}

/// A rollback accepts only a release older than the running one.
pub fn is_rollback(current: &str, offered: &str) -> bool {
    match (semver::Version::parse(current.trim_start_matches('v')), semver::Version::parse(offered.trim_start_matches('v'))) {
        (Ok(c), Ok(o)) => o < c,
        _ => false,
    }
}

fn updater<R: Runtime>(app: &AppHandle<R>, feed: &Feed, before_exit: impl Fn() + Send + Sync + 'static) -> Result<tauri_plugin_updater::Updater, String> {
    updater_for(app, feed, false, before_exit)
}

fn updater_for<R: Runtime>(app: &AppHandle<R>, feed: &Feed, rollback: bool, before_exit: impl Fn() + Send + Sync + 'static) -> Result<tauri_plugin_updater::Updater, String> {
    let url = tauri::Url::parse(&feed.endpoint).map_err(|e| format!("The update address is not valid ({e})."))?;
    let mut b = app.updater_builder();
    if rollback {
        b = b.version_comparator(|current, remote| is_rollback(&current.to_string(), &remote.version.to_string()));
    }
    b.pubkey(feed.pubkey.clone())
        .endpoints(vec![url])
        .map_err(|e| e.to_string())?
        .timeout(Duration::from_secs(20))
        .on_before_exit(before_exit)
        .build()
        .map_err(|e| e.to_string())
}

/// The installer's file name for a version.
fn installer_name(version: &str) -> String {
    format!("PrismStatistics_{version}_x64-setup.exe")
}

/// An installer is fetched only from its own release, under its own name.
fn check_address(url: &str, downloads: &str, version: &str) -> Result<(), String> {
    if url == format!("{downloads}v{version}/{}", installer_name(version)) {
        return Ok(());
    }
    Err(format!("The address the update was announced at is not version {version}'s own release page, so it was not downloaded."))
}

/// The name of the file a signature was made for, from its trusted comment, which the signature covers: the download is
/// checked against the key first, so the comment is the maintainer's.
fn signed_name(bytes: &[u8], signature: &str, pubkey: &str) -> Result<String, String> {
    use base64::Engine;
    let text = |s: &str| base64::engine::general_purpose::STANDARD.decode(s.trim()).ok().and_then(|b| String::from_utf8(b).ok()).ok_or("The update's signature can't be read.");
    let key = minisign_verify::PublicKey::decode(&text(pubkey)?).map_err(|e| e.to_string())?;
    let signature = minisign_verify::Signature::decode(&text(signature)?).map_err(|e| e.to_string())?;
    key.verify(bytes, &signature, true).map_err(|e| e.to_string())?;
    signature.trusted_comment().split('\t').find_map(|part| part.strip_prefix("file:")).map(|name| name.trim().to_string()).ok_or_else(|| "The update's signature doesn't name a file.".to_string())
}

/// The announced installer, downloaded from its own release, signed with the update key, and signed under the name of
/// the version that was announced.
async fn download_checked(update: &Update, feed: &Feed, on_chunk: impl FnMut(usize, Option<u64>)) -> Result<Vec<u8>, String> {
    check_address(update.download_url.as_str(), &feed.downloads, &update.version)?;
    let bytes = update.download(on_chunk, || {}).await.map_err(|e| e.to_string())?;
    let name = signed_name(&bytes, &update.signature, &feed.pubkey)?;
    if name != installer_name(&update.version) {
        return Err(format!("The file was signed as {name}, not as version {}.", update.version));
    }
    Ok(bytes)
}

/// Asks the feed whether a version newer than this one exists. The one request, made only when this is called.
pub async fn check_update<R: Runtime>(app: &AppHandle<R>, feed: &Feed) -> Result<Option<Update>, String> {
    let up = updater(app, feed, || {})?;
    up.check().await.map_err(|e| format!("Couldn't check for updates: {e}"))
}

/// The Check button.
pub async fn check<R: Runtime>(app: &AppHandle<R>, feed: &Feed) -> Result<Value, String> {
    if !feed.is_set_up() {
        return Err(NOT_SET_UP.into());
    }
    Ok(match check_update(app, feed).await? {
        Some(u) => json!({ "available": true, "version": u.version, "notes": u.body.clone().unwrap_or_default(), "date": u.date.map(|d| d.to_string()).unwrap_or_default() }),
        None => json!({ "available": false }),
    })
}

/// The Install button: checks again (the feed may have moved on), downloads, verifies the signature and the version it
/// was signed for, saves a recovery copy of unsaved work (`before_exit`), and runs the installer, which replaces the program.
pub async fn install<R: Runtime>(app: &AppHandle<R>, feed: &Feed, before_exit: impl Fn() + Send + Sync + 'static) -> Result<Value, String> {
    if !feed.is_set_up() {
        return Err(NOT_SET_UP.into());
    }
    let up = updater(app, feed, before_exit)?;
    let Some(update) = up.check().await.map_err(|e| format!("Couldn't check for updates: {e}"))? else {
        return Ok(json!({ "installed": false }));
    };
    let handle = app.clone();
    let mut received: u64 = 0;
    let bytes = download_checked(&update, feed, move |chunk, total| {
        received += chunk as u64;
        let _ = handle.emit("update-progress", json!({ "received": received, "total": total }));
    })
    .await
    .map_err(|e| format!("The update wasn't installed: {e}"))?;
    update.install(bytes).map_err(|e| format!("The update wasn't installed: {e}"))?;
    Ok(json!({ "installed": true, "version": update.version }))
}

/// The teaching channel: the term's release, whether it is newer than this copy or older. `install` false only says
/// which; true downloads, checks and installs it as `install` and `rollback` do.
pub async fn teaching<R: Runtime>(app: &AppHandle<R>, feed: &Feed, install: bool, before_exit: impl Fn() + Send + Sync + 'static) -> Result<Value, String> {
    if !feed.is_set_up() {
        return Err(NOT_SET_UP.into());
    }
    if let Some(u) = check_update(app, feed).await? {
        if !install {
            return Ok(json!({ "available": true, "direction": "newer", "version": u.version, "notes": u.body.clone().unwrap_or_default() }));
        }
        return self::install(app, feed, before_exit).await;
    }
    let older = rollback(app, feed, install, before_exit).await?;
    if older["available"] == false {
        return Ok(json!({ "available": false, "current": true }));
    }
    let mut v = older;
    v["direction"] = json!("older");
    Ok(v)
}

/// The advisories file, checked against the update key and the name it was signed under.
pub fn advisories_checked(bytes: &[u8], signature: &str, pubkey: &str) -> Result<(), String> {
    let name = signed_name(bytes, signature, pubkey).map_err(|e| format!("The advisories' signature doesn't check out ({e}), so they weren't read."))?;
    if name != "advisories.json" {
        return Err(format!("The file was signed as {name}, not as advisories.json, so it wasn't read."));
    }
    Ok(())
}

/// Return to the previous version: `install` false only says which older version is offered; true downloads it,
/// verifies the signature with the same key and the version it was signed for, saves the recovery copy and runs its installer.
pub async fn rollback<R: Runtime>(app: &AppHandle<R>, feed: &Feed, install: bool, before_exit: impl Fn() + Send + Sync + 'static) -> Result<Value, String> {
    if !feed.is_set_up() {
        return Err("Returning to the previous version is not set up in this copy of PrismStatistics.".into());
    }
    let up = updater_for(app, feed, true, before_exit)?;
    let Some(update) = up.check().await.map_err(|e| format!("Couldn't reach the release page: {e}"))? else {
        return Ok(json!({ "available": false }));
    };
    if !install {
        return Ok(json!({ "available": true, "version": update.version, "notes": update.body.clone().unwrap_or_default() }));
    }
    let bytes = download_checked(&update, feed, |_, _| {}).await.map_err(|e| format!("The earlier version wasn't installed: {e}"))?;
    update.install(bytes).map_err(|e| format!("The earlier version wasn't installed: {e}"))?;
    Ok(json!({ "installed": true, "version": update.version }))
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;
    use tauri::test::{mock_builder, mock_context, noop_assets, MockRuntime};

    // A test-only key pair and a file signed with it (the same fixtures PrismQDA's tests use); never a release key.
    const PUB: &str = include_str!("../tests/fixtures/update-test.pub");
    const OTHER_PUB: &str = include_str!("../tests/fixtures/update-other.pub");
    const SIGNATURE: &str = include_str!("../tests/fixtures/update-setup.bin.sig");
    const SETUP: &[u8] = include_bytes!("../tests/fixtures/update-setup.bin");
    // The same file signed as PrismStatistics_9.9.9_x64-setup.exe, with a key made for this and thrown away.
    const NAMED_PUB: &str = include_str!("../tests/fixtures/update-named.pub");
    const NAMED_SIGNATURE: &str = include_str!("../tests/fixtures/update-named.sig");

    fn app() -> tauri::App<MockRuntime> {
        let mut context = mock_context(noop_assets());
        context.config_mut().plugins.0.insert("updater".into(), json!({ "pubkey": "", "endpoints": [], "windows": { "installMode": "passive" } }));
        mock_builder().plugin(tauri_plugin_updater::Builder::new().build()).build(context).expect("the mock app builds")
    }

    struct Server {
        base: String,
        requests: Arc<Mutex<Vec<String>>>,
    }

    /// A feed on this computer: `/latest.json` announces `version`, and its installer's address gives `bytes`.
    fn serve(version: &str, bytes: &'static [u8], status_for_feed: u16) -> Server {
        serve_signed(version, bytes, status_for_feed, SIGNATURE, None)
    }

    fn serve_signed(version: &str, bytes: &'static [u8], status_for_feed: u16, signature: &str, address: Option<&str>) -> Server {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let base = format!("http://127.0.0.1:{}", server.server_addr().to_ip().unwrap().port());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&requests);
        let manifest = json!({
            "version": version,
            "notes": "Fixes for the test.",
            "pub_date": "2026-11-15T12:00:00Z",
            "platforms": { "windows-x86_64": { "signature": signature.trim(), "url": address.map_or_else(|| format!("{base}/v{version}/{}", installer_name(version)), str::to_string) } },
        })
        .to_string();
        std::thread::spawn(move || {
            for request in server.incoming_requests() {
                let url = request.url().to_string();
                log.lock().unwrap().push(url.clone());
                let response = if url == "/latest.json" && status_for_feed == 200 {
                    tiny_http::Response::from_string(manifest.clone()).with_header("Content-Type: application/json".parse::<tiny_http::Header>().unwrap()).boxed()
                } else if url.ends_with("-setup.exe") {
                    tiny_http::Response::from_data(bytes.to_vec()).boxed()
                } else {
                    tiny_http::Response::from_string("not here").with_status_code(status_for_feed.max(404)).boxed()
                };
                let _ = request.respond(response);
            }
        });
        Server { base, requests }
    }

    fn feed(server: &Server, pubkey: &str) -> Feed {
        Feed { endpoint: format!("{}/latest.json", server.base), pubkey: pubkey.trim().to_string(), downloads: format!("{}/", server.base) }
    }

    fn block_on<T>(f: impl std::future::Future<Output = T>) -> T {
        tauri::async_runtime::block_on(f)
    }

    #[test]
    fn without_a_key_or_an_address_nothing_is_ever_asked() {
        let app = app();
        let server = serve("9.9.9", SETUP, 200);
        for f in [Feed { endpoint: String::new(), ..feed(&server, PUB) }, feed(&server, "")] {
            assert!(!f.is_set_up());
            assert_eq!(state(app.handle(), &f, &f)["set_up"], false);
            assert!(block_on(rollback(app.handle(), &f, false, || {})).unwrap_err().contains("not set up"));
            assert!(block_on(check(app.handle(), &f)).unwrap_err().contains("not set up"));
            assert!(block_on(install(app.handle(), &f, || {})).unwrap_err().contains("not set up"));
        }
        assert!(server.requests.lock().unwrap().is_empty(), "nothing was asked of the server");
        assert_eq!(Feed::built_in().is_set_up(), !PUBKEY.is_empty());
        assert!(Feed::built_in().endpoint.starts_with("https://github.com/"), "the address is a secure one, on GitHub");
        assert!(ENDPOINT.ends_with("/releases/latest/download/latest.json") && ROLLBACK_ENDPOINT.ends_with("/releases/latest/download/previous.json"), "the newest full release's files");
        assert_eq!(Feed::built_in().host(), "github.com");
        assert_eq!((Feed::built_in().downloads.as_str(), Feed::rollback().downloads.as_str()), (DOWNLOADS, DOWNLOADS));
    }

    #[test]
    fn a_newer_version_is_announced_and_the_same_or_an_older_one_is_not() {
        let app = app();
        let newer = serve("9.9.9", SETUP, 200);
        let found = block_on(check(app.handle(), &feed(&newer, PUB))).unwrap();
        assert_eq!((found["available"].as_bool(), found["version"].as_str(), found["notes"].as_str()), (Some(true), Some("9.9.9"), Some("Fixes for the test.")));
        assert_eq!(newer.requests.lock().unwrap().as_slice(), ["/latest.json"], "one request, for the feed only");
        let older = serve("0.0.1", SETUP, 200);
        assert_eq!(block_on(check(app.handle(), &feed(&older, PUB))).unwrap()["available"], false);
        let current = app.handle().package_info().version.to_string();
        assert_eq!(block_on(check(app.handle(), &feed(&serve(&current, SETUP, 200), PUB))).unwrap()["available"], false, "this very version is not an update");
    }

    #[test]
    fn rollback_offers_only_an_older_version() {
        assert!(is_rollback("0.2.1", "0.2.0"));
        assert!(!is_rollback("0.2.0", "0.2.0"));
        assert!(!is_rollback("0.2.0", "0.3.0"));
        assert!(!is_rollback("0.2.0", "not a version"));
        let app = app();
        let older = serve("0.0.1", SETUP, 200);
        let offered = block_on(rollback(app.handle(), &feed(&older, PUB), false, || {})).unwrap();
        assert_eq!((offered["available"].as_bool(), offered["version"].as_str()), (Some(true), Some("0.0.1")));
        assert_eq!(older.requests.lock().unwrap().as_slice(), ["/latest.json"], "asking downloads nothing");
        let newer = serve("9.9.9", SETUP, 200);
        assert_eq!(block_on(rollback(app.handle(), &feed(&newer, PUB), false, || {})).unwrap()["available"], false, "a newer version is never a rollback");
    }

    #[test]
    fn a_missing_feed_or_nobody_listening_fails_in_words() {
        let app = app();
        assert!(block_on(check(app.handle(), &feed(&serve("9.9.9", SETUP, 404), PUB))).unwrap_err().starts_with("Couldn't check for updates"));
        let nobody = Feed { endpoint: "http://127.0.0.1:1/latest.json".into(), pubkey: PUB.trim().into(), downloads: "http://127.0.0.1:1/".into() };
        assert!(block_on(check(app.handle(), &nobody)).is_err());
    }

    /// Run by hand against an installer `python tools/release.py build --sign --updates` made: PRISM_REAL_SETUP_DIR is its
    /// folder (the installer, its .sig and latest.json) and PRISM_REAL_PUBKEY_FILE the update key's .pub. The real file, as
    /// the feed announces it, must pass, and the same file with one byte changed must not.
    #[test]
    #[ignore = "needs an installer built with --updates; set PRISM_REAL_SETUP_DIR and PRISM_REAL_PUBKEY_FILE"]
    fn a_real_built_setup_passes_and_a_changed_one_does_not() {
        let dir = std::path::PathBuf::from(std::env::var("PRISM_REAL_SETUP_DIR").expect("PRISM_REAL_SETUP_DIR"));
        let pubkey = std::fs::read_to_string(std::env::var("PRISM_REAL_PUBKEY_FILE").expect("PRISM_REAL_PUBKEY_FILE")).unwrap();
        let feed_file: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("latest.json")).unwrap()).unwrap();
        let url = feed_file["platforms"]["windows-x86_64"]["url"].as_str().unwrap();
        let name = url.rsplit('/').next().unwrap();
        let bytes: &'static [u8] = Box::leak(std::fs::read(dir.join(name)).unwrap().into_boxed_slice());
        let signature = feed_file["platforms"]["windows-x86_64"]["signature"].as_str().unwrap().to_string();
        let app = app();
        for (file, should_pass) in [(bytes, true), (Box::leak({ let mut b = bytes.to_vec(); let at = b.len() / 2; b[at] ^= 1; b.into_boxed_slice() }) as &'static [u8], false)] {
            let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
            let base = format!("http://127.0.0.1:{}", server.server_addr().to_ip().unwrap().port());
            let manifest = json!({ "version": "99.0.0", "notes": "", "pub_date": "2026-11-15T12:00:00Z", "platforms": { "windows-x86_64": { "signature": signature.clone(), "url": format!("{base}/setup.exe") } } }).to_string();
            std::thread::spawn(move || {
                for request in server.incoming_requests() {
                    let response = if request.url() == "/latest.json" { tiny_http::Response::from_string(manifest.clone()).boxed() } else { tiny_http::Response::from_data(file.to_vec()).boxed() };
                    let _ = request.respond(response);
                }
            });
            let f = Feed { endpoint: format!("{base}/latest.json"), pubkey: pubkey.trim().to_string(), downloads: format!("{base}/") };
            if should_pass {
                assert_eq!(signed_name(file, &signature, &f.pubkey).unwrap(), name, "the signature names the installer");
                check_address(url, DOWNLOADS, feed_file["version"].as_str().unwrap()).unwrap();
            }
            let update = block_on(check_update(app.handle(), &f)).unwrap().expect("announced");
            assert_eq!(block_on(update.download(|_, _| {}, || {})).is_ok(), should_pass);
        }
    }

    #[test]
    fn the_signature_must_be_for_the_version_announced() {
        let app = app();
        let get = |server: &Server, key: &str| {
            let f = feed(server, key);
            let update = block_on(check_update(app.handle(), &f)).unwrap().expect("announced");
            block_on(download_checked(&update, &f, |_, _| {}))
        };
        assert_eq!(get(&serve_signed("9.9.9", SETUP, 200, NAMED_SIGNATURE, None), NAMED_PUB).expect("signed as 9.9.9"), SETUP);
        // The same good signature under another version's announcement, and a good signature for another file.
        assert!(get(&serve_signed("9.9.10", SETUP, 200, NAMED_SIGNATURE, None), NAMED_PUB).unwrap_err().contains("signed as PrismStatistics_9.9.9_x64-setup.exe"));
        assert!(get(&serve("9.9.9", SETUP, 200), PUB).unwrap_err().contains("signed as fixture-setup.bin"));
        assert!(get(&serve_signed("9.9.9", SETUP, 200, NAMED_SIGNATURE, None), PUB).is_err(), "another key's signature");
        // The name can't be edited: the signature covers it.
        use base64::Engine;
        let b64 = base64::engine::general_purpose::STANDARD;
        let edited = String::from_utf8(b64.decode(NAMED_SIGNATURE.trim()).unwrap()).unwrap().replace("_9.9.9_", "_9.9.10_");
        assert!(get(&serve_signed("9.9.10", SETUP, 200, &b64.encode(edited), None), NAMED_PUB).is_err(), "an edited comment");
        // Installing and returning to the previous version go through the same check.
        let wrong = serve_signed("9.9.10", SETUP, 200, NAMED_SIGNATURE, None);
        assert!(block_on(install(app.handle(), &feed(&wrong, NAMED_PUB), || {})).unwrap_err().contains("signed as"));
        let wrong = serve_signed("0.0.1", SETUP, 200, NAMED_SIGNATURE, None);
        assert!(block_on(rollback(app.handle(), &feed(&wrong, NAMED_PUB), true, || {})).unwrap_err().contains("signed as"));
    }

    #[test]
    fn an_installer_is_fetched_only_from_its_own_release() {
        let app = app();
        let elsewhere = serve("9.9.9", SETUP, 200);
        let address = format!("{}/v9.9.9/{}", elsewhere.base, installer_name("9.9.9"));
        let server = serve_signed("9.9.9", SETUP, 200, NAMED_SIGNATURE, Some(&address));
        assert!(block_on(install(app.handle(), &feed(&server, NAMED_PUB), || {})).unwrap_err().contains("own release page"));
        assert!(elsewhere.requests.lock().unwrap().is_empty(), "the other host is never asked");
        let own = |v: &str| format!("{DOWNLOADS}v{v}/{}", installer_name(v));
        assert!(check_address(&own("0.2.2"), DOWNLOADS, "0.2.2").is_ok());
        for bad in [
            own("0.2.1"),
            own("0.2.2").replace("https:", "http:"),
            own("0.2.2").replace("github.com", "github.com.example.org"),
            own("0.2.2").replace("github.com", "me@github.com"),
            own("0.2.2").replace("prism_statistics", "other"),
            own("0.2.2") + "?x=1",
            format!("{DOWNLOADS}v0.2.2/../v0.2.1/{}", installer_name("0.2.2")),
        ] {
            assert!(check_address(&bad, DOWNLOADS, "0.2.2").is_err(), "{bad}");
        }
    }

    #[test]
    fn only_the_file_signed_with_the_built_in_key_is_accepted() {
        let app = app();
        let good = serve("9.9.9", SETUP, 200);
        let update = block_on(check_update(app.handle(), &feed(&good, PUB))).unwrap().expect("a newer version");
        assert_eq!(block_on(update.download(|_, _| {}, || {})).expect("the signed file passes"), SETUP);
        let tampered: &'static [u8] = Box::leak({
            let mut b = SETUP.to_vec();
            b[3] ^= 1;
            b.into_boxed_slice()
        });
        let update = block_on(check_update(app.handle(), &feed(&serve("9.9.9", tampered, 200), PUB))).unwrap().expect("announced");
        assert!(block_on(update.download(|_, _| {}, || {})).is_err(), "a changed file is refused");
        let update = block_on(check_update(app.handle(), &feed(&good, OTHER_PUB))).unwrap().expect("announced");
        assert!(block_on(update.download(|_, _| {}, || {})).is_err(), "a signature from another key is refused");
    }
}
