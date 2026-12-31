// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Holds `p2p://` deep links, including the one that launched the app, until
//! the renderer has installed `window.quantlinksHandleDeepLink`.

#![allow(
    clippy::disallowed_methods,
    reason = "deep-link delivery measures monotonic duplicate suppression and retry pacing in the desktop shell, not layered node configuration"
)]

use std::collections::VecDeque;
use std::sync::mpsc;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use tauri::plugin::TauriPlugin;
use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Listener, Manager, Wry};
use tauri_plugin_deep_link::DeepLinkExt;

const MAX_QUEUED: usize = 8;
const MAX_LINK_BYTES: usize = 8_192;
/// Windows and Linux report one launch through both plugins.
const DUPLICATE_WINDOW: Duration = Duration::from_secs(2);
const RETRY: Duration = Duration::from_millis(250);
const ACK_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Default)]
struct Queue {
    pending: VecDeque<(u64, String)>,
    next: u64,
    last: Option<(String, Instant)>,
    loaded: bool,
    flushing: bool,
}

impl Queue {
    /// Accepts one link. Returns whether it is a valid `p2p://` link.
    fn push(&mut self, url: &str, now: Instant) -> bool {
        let valid = url.len() <= MAX_LINK_BYTES
            && url
                .get(..6)
                .is_some_and(|scheme| scheme.eq_ignore_ascii_case("p2p://"))
            && !url.chars().any(char::is_control);
        if !valid {
            return false;
        }
        let url = format!("p2p://{}", &url[6..]);
        let key = url.trim_end_matches('/').to_owned();
        let duplicate = self.last.as_ref().is_some_and(|(last, at)| {
            *last == key && now.saturating_duration_since(*at) < DUPLICATE_WINDOW
        });
        if duplicate || self.pending.iter().any(|(_, held)| *held == url) {
            return true;
        }
        self.last = Some((key, now));
        if self.pending.len() >= MAX_QUEUED {
            self.pending.pop_front();
        }
        self.next += 1;
        self.pending.push_back((self.next, url));
        true
    }

    fn ack(&mut self, id: u64) {
        self.pending.retain(|(held, _)| *held != id);
    }
}

#[derive(Clone, Default)]
struct Shared(Arc<Mutex<Queue>>);

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Queue> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Builds the script that hands one link over and reports whether the
/// renderer took it. The id guards against a repeated handoff.
fn script(id: u64, url: &str) -> Option<String> {
    let encoded = serde_json::to_string(url).ok()?;
    Some(format!(
        "(function(){{var w=window;if(w.__quantlinksDeepLinkDone>={id})return 'taken';\
         if(typeof w.quantlinksHandleDeepLink!=='function')return 'wait';\
         w.__quantlinksDeepLinkDone={id};\
         try{{w.quantlinksHandleDeepLink({encoded});}}catch(e){{console.error(e);}}\
         return 'taken';}})()"
    ))
}

/// Queues a link and brings the main window forward.
pub fn deliver(app: &AppHandle, url: &str) {
    let Some(shared) = app.try_state::<Shared>() else {
        return;
    };
    if !shared.lock().push(url, Instant::now()) {
        return;
    }
    if let Some(window) = app.get_webview_window("main") {
        let _shown = window.show();
        let _focused = window.set_focus();
    }
    flush(app, &shared);
}

fn flush(app: &AppHandle, shared: &Shared) {
    {
        let mut queue = shared.lock();
        if !queue.loaded || queue.flushing || queue.pending.is_empty() {
            return;
        }
        queue.flushing = true;
    }
    let app = app.clone();
    let worker = shared.clone();
    let spawned = std::thread::Builder::new()
        .name("ql-deep-links".into())
        .spawn(move || run(&app, &worker));
    if let Err(error) = spawned {
        shared.lock().flushing = false;
        eprintln!("failed to deliver deep link to renderer: {error}");
    }
}

fn run(app: &AppHandle, shared: &Shared) {
    loop {
        let (id, url) = {
            let mut queue = shared.lock();
            match queue.pending.front().filter(|_| queue.loaded) {
                Some(next) => next.clone(),
                None => {
                    queue.flushing = false;
                    return;
                }
            }
        };
        let (Some(window), Some(code)) = (app.get_webview_window("main"), script(id, &url)) else {
            shared.lock().flushing = false;
            return;
        };
        let (sender, receiver) = mpsc::channel();
        let sent = window.eval_with_callback(code, move |result| {
            let _delivered = sender.send(result);
        });
        let taken = sent.is_ok()
            && receiver
                .recv_timeout(ACK_TIMEOUT)
                .is_ok_and(|result| result.contains("taken"));
        if taken {
            shared.lock().ack(id);
        } else {
            std::thread::sleep(RETRY);
        }
    }
}

/// Registers the queue. Install after the deep-link plugin.
pub fn plugin() -> TauriPlugin<Wry> {
    tauri::plugin::Builder::new("quantlinks-deep-links")
        .setup(|app, _api| {
            let shared = Shared::default();
            {
                let mut queue = shared.lock();
                let now = Instant::now();
                for arg in std::env::args_os().skip(1) {
                    if let Some(arg) = arg.to_str() {
                        queue.push(arg, now);
                    }
                }
                if let Ok(Some(urls)) = app.deep_link().get_current() {
                    for url in urls {
                        queue.push(url.as_str(), now);
                    }
                }
            }
            app.manage(shared);
            let handle = app.clone();
            app.listen_any("deep-link://new-url", move |event| {
                let urls: Vec<String> = serde_json::from_str(event.payload()).unwrap_or_default();
                if urls.is_empty()
                    && let Some(window) = handle.get_webview_window("main")
                {
                    let _shown = window.show();
                    let _focused = window.set_focus();
                }
                for url in urls {
                    deliver(&handle, &url);
                }
            });
            Ok(())
        })
        .on_page_load(|webview, payload| {
            if webview.label() != "main" {
                return;
            }
            let app = webview.app_handle();
            let Some(shared) = app.try_state::<Shared>() else {
                return;
            };
            let finished = payload.event() == PageLoadEvent::Finished;
            shared.lock().loaded = finished;
            if finished {
                flush(app, &shared);
            }
        })
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queues_until_acknowledged() {
        let mut queue = Queue::default();
        let now = Instant::now();
        assert!(!queue.push("https://example.com", now));
        assert!(queue.push("P2P://share/share-1", now));
        assert!(queue.push("p2p://share/share-1/", now));
        assert_eq!(queue.pending.len(), 1);
        assert_eq!(queue.pending[0].1, "p2p://share/share-1");
        queue.ack(1);
        assert!(queue.pending.is_empty());
        assert!(queue.push("p2p://share/share-1", now + DUPLICATE_WINDOW));
        assert_eq!(queue.pending.len(), 1);
        for index in 0..20 {
            queue.push(&format!("p2p://share/share-{index}"), now);
        }
        assert_eq!(queue.pending.len(), MAX_QUEUED);
    }

    #[test]
    fn script_quotes_the_link() {
        let code = script(3, "p2p://x/\");alert(1)//").unwrap();
        assert!(code.contains(r#"("p2p://x/\");alert(1)//")"#));
    }
}
