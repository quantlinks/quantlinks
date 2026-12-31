// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Built-in content viewer: resolves `p2p://site` links and local `file://` pages.

use std::fs;
use std::io::{ErrorKind, Read as _, Write as _};
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use net_web::publication::Link;
use serde_json::{Value, json};

use super::util::*;
use super::{Ctx, Feature, Reply, unknown};

const MAX_REQUEST_HEAD: usize = 16 * 1024;
const MAX_FILE_BYTES: usize = 64 * 1024 * 1024;
const HEAD_TIMEOUT_MS: u64 = 5_000;
const READ_TIMEOUT_MS: u64 = 10_000;

struct FilePreview {
    id: String,
    origin: String,
    base: String,
    host: String,
    token: String,
    root: PathBuf,
    closed: Arc<AtomicBool>,
}

impl FilePreview {
    fn close(&self) {
        self.closed.store(true, Ordering::Relaxed);
    }
}

enum Current {
    Site { preview_id: String },
    File(Arc<FilePreview>),
}

#[derive(Default)]
struct Browser {
    current: Mutex<Option<Current>>,
}

fn percent_decode(value: &str) -> Option<Vec<u8>> {
    let raw = value.as_bytes();
    let mut out = Vec::with_capacity(raw.len());
    let mut index = 0;
    while index < raw.len() {
        if raw[index] == b'%' {
            let pair = value.get(index + 1..index + 3)?;
            let byte = u8::from_str_radix(pair, 16).ok()?;
            out.push(byte);
            index += 3;
        } else {
            out.push(raw[index]);
            index += 1;
        }
    }
    Some(out)
}

fn file_path(raw: &str) -> WfResult<(PathBuf, PathBuf, String)> {
    let value = raw.trim();
    let rest = value
        .strip_prefix("file://")
        .ok_or_else(|| invalid("a file:// URL is required"))?;
    let decoded = percent_decode(rest).ok_or_else(|| invalid("the file URL is malformed"))?;
    let text = String::from_utf8(decoded).map_err(|_| invalid("the file URL is not UTF-8"))?;
    #[cfg(windows)]
    let text = if text.starts_with('/') && text.as_bytes().get(2) == Some(&b':') {
        text[1..].to_owned()
    } else {
        text
    };
    let path = PathBuf::from(text);
    if !path.is_absolute() {
        return Err(invalid("the file URL must be an absolute path"));
    }
    let metadata =
        fs::metadata(&path).map_err(|_| missing("the local file or directory does not exist"))?;
    let (root, file) = if metadata.is_dir() {
        (path.clone(), path.join("index.html"))
    } else {
        (
            path.parent()
                .map(Path::to_path_buf)
                .ok_or_else(|| invalid("the file has no parent directory"))?,
            path.clone(),
        )
    };
    let root =
        fs::canonicalize(&root).map_err(|_| missing("the local directory cannot be read"))?;
    let file = fs::canonicalize(&file).map_err(|_| missing("the local page cannot be read"))?;
    if !file.starts_with(&root) || !file.is_file() {
        return Err(invalid("the local page is outside its directory"));
    }
    let start = file
        .strip_prefix(&root)
        .ok()
        .and_then(|path| path.to_str())
        .map(|path| path.replace('\\', "/"))
        .filter(|path| !path.is_empty())
        .ok_or_else(|| invalid("the local page name is invalid"))?;
    Ok((root, file, start))
}

fn bind() -> WfResult<(Vec<TcpListener>, u16)> {
    let broken = |_| unavailable("cannot open a local viewer listener");
    for _ in 0..8 {
        let v4 = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(broken)?;
        let port = v4.local_addr().map_err(broken)?.port();
        let mut listeners = vec![v4];
        match TcpListener::bind(SocketAddr::from((Ipv6Addr::LOCALHOST, port))) {
            Ok(v6) => listeners.push(v6),
            Err(error)
                if matches!(
                    error.kind(),
                    ErrorKind::AddrInUse | ErrorKind::PermissionDenied
                ) =>
            {
                continue;
            }
            Err(_) => {}
        }
        for listener in &listeners {
            listener.set_nonblocking(true).map_err(broken)?;
        }
        return Ok((listeners, port));
    }
    Err(unavailable("cannot open a local viewer listener"))
}

fn accept_loop(preview: Arc<FilePreview>, listeners: Vec<TcpListener>) {
    while !preview.closed.load(Ordering::Relaxed) {
        let mut idle = true;
        for listener in &listeners {
            match listener.accept() {
                Ok((stream, from)) if from.ip().is_loopback() => {
                    idle = false;
                    let preview = Arc::clone(&preview);
                    drop(
                        std::thread::Builder::new()
                            .name("ql-file-view".into())
                            .spawn(move || {
                                drop(handle(&preview, stream));
                            }),
                    );
                }
                Ok(_) => {}
                Err(error) if error.kind() == ErrorKind::WouldBlock => {}
                Err(_) => {}
            }
        }
        if idle {
            std::thread::sleep(Duration::from_millis(15));
        }
    }
}

fn read_head(stream: &mut TcpStream) -> Option<String> {
    stream.set_nonblocking(false).ok()?;
    stream
        .set_read_timeout(Some(Duration::from_millis(HEAD_TIMEOUT_MS)))
        .ok()?;
    let mut data = Vec::new();
    let mut buf = [0_u8; 2048];
    while data.len() < MAX_REQUEST_HEAD {
        let n = stream.read(&mut buf).ok()?;
        if n == 0 {
            return None;
        }
        data.extend_from_slice(&buf[..n]);
        if let Some(end) = data.windows(4).position(|w| w == b"\r\n\r\n") {
            data.truncate(end);
            return String::from_utf8(data).ok();
        }
    }
    None
}

fn mime(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "wasm" => "application/wasm",
        "mp3" => "audio/mpeg",
        "ogg" => "audio/ogg",
        "wav" => "audio/wav",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        _ => "application/octet-stream",
    }
}

fn respond(
    stream: &mut TcpStream,
    origin: &str,
    status: u16,
    mime: &str,
    body: &[u8],
    head_only: bool,
) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        404 => "Not Found",
        405 => "Method Not Allowed",
        416 => "Range Not Satisfiable",
        421 => "Misdirected Request",
        _ => "Bad Request",
    };
    let csp = format!(
        concat!(
            "sandbox allow-scripts; default-src 'none'; ",
            "img-src {origin} data: blob:; ",
            "style-src {origin} 'unsafe-inline'; ",
            "font-src {origin} data:; media-src {origin}; ",
            "script-src {origin} 'unsafe-inline'; ",
            "connect-src 'none'; object-src 'none'; worker-src 'none'; ",
            "form-action 'none'; base-uri 'none'"
        ),
        origin = origin
    );
    let referrer = "unsafe-url";
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {mime}\r\nContent-Length: {}\r\n\
         Content-Security-Policy: {csp}\r\nX-Content-Type-Options: nosniff\r\n\
         Referrer-Policy: {referrer}\r\nX-DNS-Prefetch-Control: off\r\n\
         Cache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream
        .set_write_timeout(Some(Duration::from_millis(READ_TIMEOUT_MS)))
        .ok();
    stream.write_all(head.as_bytes())?;
    if !head_only {
        stream.write_all(body)?;
    }
    stream.flush()
}

fn handle(preview: &FilePreview, mut stream: TcpStream) -> std::io::Result<()> {
    let Some(head) = read_head(&mut stream) else {
        return Ok(());
    };
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or("").split(' ');
    let (Some(method), Some(target), Some(version), None) =
        (first.next(), first.next(), first.next(), first.next())
    else {
        return respond(
            &mut stream,
            &preview.origin,
            400,
            "text/plain",
            b"Bad Request",
            false,
        );
    };
    let head_only = match method {
        "GET" => false,
        "HEAD" => true,
        _ => {
            return respond(
                &mut stream,
                &preview.origin,
                405,
                "text/plain",
                b"Method Not Allowed",
                false,
            );
        }
    };
    if !version.starts_with("HTTP/1.") {
        return respond(
            &mut stream,
            &preview.origin,
            400,
            "text/plain",
            b"Bad Request",
            false,
        );
    }
    let mut host = None;
    let mut referer = None;
    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        if name.eq_ignore_ascii_case("host") {
            if host.replace(value.trim().to_owned()).is_some() {
                return respond(
                    &mut stream,
                    &preview.origin,
                    400,
                    "text/plain",
                    b"Bad Request",
                    false,
                );
            }
        } else if name.eq_ignore_ascii_case("referer") {
            referer = Some(value.trim().to_owned());
        }
    }
    if host.as_deref() != Some(preview.host.as_str()) {
        return respond(
            &mut stream,
            &preview.origin,
            421,
            "text/plain",
            b"Misdirected Request",
            false,
        );
    }
    let raw = target.split(['?', '#']).next().unwrap_or("/");
    let token_prefix = format!("/{}", preview.token);
    let encoded = if let Some(rest) = raw.strip_prefix(&token_prefix) {
        rest
    } else if referer.as_deref().is_some_and(|value| {
        value.strip_prefix(&preview.origin).is_some_and(|path| {
            let path = path.split(['?', '#']).next().unwrap_or("");
            path == format!("/{}", preview.token)
                || path.starts_with(&format!("/{}/", preview.token))
        })
    }) {
        raw
    } else {
        return respond(
            &mut stream,
            &preview.origin,
            404,
            "text/plain",
            b"Not Found",
            head_only,
        );
    };
    let Some(decoded) = percent_decode(encoded.trim_start_matches('/')) else {
        return respond(
            &mut stream,
            &preview.origin,
            400,
            "text/plain",
            b"Bad Request",
            head_only,
        );
    };
    let Ok(relative) = String::from_utf8(decoded) else {
        return respond(
            &mut stream,
            &preview.origin,
            400,
            "text/plain",
            b"Bad Request",
            head_only,
        );
    };
    let relative = if relative.is_empty() {
        "index.html"
    } else {
        relative.as_str()
    };
    let candidate = Path::new(relative);
    if candidate.is_absolute()
        || candidate
            .components()
            .any(|part| !matches!(part, Component::Normal(_) | Component::CurDir))
        || relative.contains('\\')
    {
        return respond(
            &mut stream,
            &preview.origin,
            404,
            "text/plain",
            b"Not Found",
            head_only,
        );
    }
    let Ok(path) = fs::canonicalize(preview.root.join(candidate)) else {
        return respond(
            &mut stream,
            &preview.origin,
            404,
            "text/plain",
            b"Not Found",
            head_only,
        );
    };
    if !path.starts_with(&preview.root) || !path.is_file() {
        return respond(
            &mut stream,
            &preview.origin,
            404,
            "text/plain",
            b"Not Found",
            head_only,
        );
    }
    let Ok(metadata) = fs::metadata(&path) else {
        return respond(
            &mut stream,
            &preview.origin,
            404,
            "text/plain",
            b"Not Found",
            head_only,
        );
    };
    if metadata.len() > MAX_FILE_BYTES as u64 {
        return respond(
            &mut stream,
            &preview.origin,
            416,
            "text/plain",
            b"File too large",
            head_only,
        );
    }
    let Ok(body) = fs::read(&path) else {
        return respond(
            &mut stream,
            &preview.origin,
            404,
            "text/plain",
            b"Not Found",
            head_only,
        );
    };
    respond(
        &mut stream,
        &preview.origin,
        200,
        mime(&path),
        &body,
        head_only,
    )
}

impl Browser {
    fn close_current(&self, ctx: &Ctx) {
        let current = locked(&self.current).take();
        match current {
            Some(Current::Site { preview_id }) => {
                drop(ctx.invoke(
                    "sites.preview_close",
                    json!({ "preview_id": preview_id }),
                    &[],
                ));
            }
            Some(Current::File(preview)) => preview.close(),
            None => {}
        }
    }

    fn open(&self, ctx: &Ctx, raw: &str) -> WfResult<Value> {
        let address = raw.trim();
        if address.is_empty() {
            return Err(invalid("enter a p2p:// site link or a local file:// path"));
        }
        self.close_current(ctx);
        if address.starts_with("file://") {
            let (root, _file, start) = file_path(address)?;
            let (listeners, port) = bind()?;
            let token = random_id()?;
            let host = format!("127.0.0.1:{port}");
            let origin = format!("http://{host}");
            let base = format!("{origin}/{token}");
            let id = random_id()?;
            let preview = Arc::new(FilePreview {
                id: id.clone(),
                origin: origin.clone(),
                base: base.clone(),
                host,
                token,
                root,
                closed: Arc::new(AtomicBool::new(false)),
            });
            let served = Arc::clone(&preview);
            std::thread::Builder::new()
                .name("ql-file-view".into())
                .spawn(move || accept_loop(served, listeners))
                .map_err(|_| unavailable("cannot start the local viewer"))?;
            let url = format!("{base}/{start}");
            *locked(&self.current) = Some(Current::File(preview));
            return Ok(json!({
                "session": id,
                "address": address,
                "url": url,
                "origin": origin,
                "sandbox": "allow-scripts",
                "kind": "file",
            }));
        }
        if address.starts_with("p2p://") {
            let link = Link::parse(address)
                .map_err(|_| invalid("this p2p:// link is not a site address"))?;
            let Link::Site { id, path } = link else {
                return Err(invalid("only p2p://site links can be opened in the viewer"));
            };
            let canonical = format!(
                "p2p://site/{id}{}",
                net_web::publication::encode_path(&path)
            );
            let preview = ctx.invoke(
                "sites.preview_open",
                json!({ "id": id.to_string(), "path": path }),
                &[],
            )?;
            let preview_id = preview.value["preview_id"]
                .as_str()
                .unwrap_or("")
                .to_owned();
            if preview_id.is_empty() {
                return Err(unavailable("the site preview did not open"));
            }
            *locked(&self.current) = Some(Current::Site {
                preview_id: preview_id.clone(),
            });
            let mut value = preview.value;
            value["session"] = json!(preview_id);
            value["address"] = json!(canonical);
            value["kind"] = json!("site");
            return Ok(value);
        }
        Err(invalid(
            "the viewer accepts p2p://site links and local file:// paths",
        ))
    }
}

impl Feature for Browser {
    fn name(&self) -> &'static str {
        "browser"
    }

    fn call(&self, ctx: &Ctx, op: &str, args: Value, _payload: &[u8]) -> WfResult<Reply> {
        match op {
            "open" => Ok(self.open(ctx, opt_arg(&args, "url"))?.into()),
            "close" => {
                self.close_current(ctx);
                Ok(json!({ "closed": true }).into())
            }
            _ => Err(unknown(op)),
        }
    }
}

pub(crate) fn open(_ctx: &Ctx) -> WfResult<Vec<Arc<dyn Feature>>> {
    Ok(vec![Arc::new(Browser::default())])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_non_local_paths() {
        assert!(file_path("file://relative/index.html").is_err());
        assert!(file_path("https://example.invalid").is_err());
    }

    #[test]
    fn accepts_local_index_pages() {
        let dir = std::env::temp_dir().join(format!("ql-browser-test-{}", random_id().unwrap()));
        fs::create_dir_all(&dir).unwrap();
        let index = dir.join("index.html");
        fs::write(&index, "<p>local</p>").unwrap();
        let url = format!("file://{}", index.display());
        let (root, file, start) = file_path(&url).unwrap();
        assert_eq!(root, fs::canonicalize(&dir).unwrap());
        assert_eq!(file, fs::canonicalize(&index).unwrap());
        assert_eq!(start, "index.html");
        fs::remove_dir_all(&dir).unwrap();
    }
}
