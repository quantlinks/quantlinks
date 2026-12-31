// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Short-lived loopback listeners that serve one site revision each.

use std::io::{ErrorKind, Read as _, Write as _};
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use net_web::publication::{decode_path, encode_path, validate_published_path};
use serde_json::{Value, json};

use super::super::Ctx;
use super::super::util::*;
use super::rpc::{Deadline, Res, fail};
use super::{Revision, Sites, normalize_path, site_id};

const MAX_PREVIEWS: usize = 4;
const TTL_MS: u64 = 10 * 60_000;
const MAX_LIFE_MS: u64 = 60 * 60_000;
const MAX_CONNECTIONS: usize = 16;
const MAX_HEAD: usize = 16 * 1024;
const HEAD_TIMEOUT_MS: u64 = 5_000;
const FETCH_TIMEOUT_MS: u64 = 20_000;

/// The iframe sandbox the client should apply. Scripts stay disabled.
const SANDBOX: &str = "allow-scripts";

struct Preview {
    id: String,
    host: String,
    origin: String,
    base: String,
    token: String,
    revision: Arc<Revision>,
    opened: u64,
    expires: AtomicU64,
    closed: AtomicBool,
    active: AtomicUsize,
    sites: Weak<Sites>,
    ctx: Weak<Ctx>,
}

#[derive(Default)]
pub(super) struct Previews {
    open: Mutex<Vec<Arc<Preview>>>,
}

impl Preview {
    fn view(&self, ctx: &Ctx) -> Value {
        let left = self
            .expires
            .load(Ordering::Relaxed)
            .saturating_sub(ctx.mono());
        json!({
            "preview_id": self.id,
            "site_id": self.revision.id,
            "sequence": self.revision.body().sequence,
            "origin": self.origin,
            "sandbox": SANDBOX,
            "expires_ms": ctx.now() + left,
        })
    }
}

impl Previews {
    fn close_where(&self, matches: impl Fn(&Preview) -> bool) -> usize {
        let mut open = locked(&self.open);
        let before = open.len();
        open.retain(|preview| {
            let gone = matches(preview);
            if gone {
                preview.closed.store(true, Ordering::Relaxed);
            }
            !gone
        });
        before - open.len()
    }

    pub(super) fn close(&self, id: &str) -> bool {
        self.close_where(|p| p.id == id) > 0
    }

    pub(super) fn close_site(&self, id: &str) {
        self.close_where(|p| p.revision.id == id);
    }

    pub(super) fn close_peer(&self, peer: &str) {
        self.close_where(|p| p.revision.publisher == peer);
    }

    pub(super) fn close_all(&self) {
        self.close_where(|_| true);
    }

    pub(super) fn expire(&self, ctx: &Ctx) {
        let now = ctx.mono();
        if self.close_where(|p| p.expires.load(Ordering::Relaxed) <= now) > 0 {
            ctx.changed();
        }
    }

    pub(super) fn count(&self) -> usize {
        locked(&self.open).len()
    }

    pub(super) fn extend(&self, ctx: &Ctx, id: &str) -> Res<Value> {
        let open = locked(&self.open);
        let preview = open
            .iter()
            .find(|p| p.id == id)
            .ok_or_else(|| fail("not_found", "this preview has closed"))?;
        let limit = preview.opened + MAX_LIFE_MS;
        let now = ctx.mono();
        if now >= limit {
            return Err(fail("expired", "this preview reached its maximum lifetime"));
        }
        preview
            .expires
            .store((now + TTL_MS).min(limit), Ordering::Relaxed);
        Ok(preview.view(ctx))
    }
}

impl Drop for Previews {
    fn drop(&mut self) {
        self.close_all();
    }
}

/// Binds both loopback families on one port, because `*.localhost` may
/// resolve to either.
fn bind() -> Res<(Vec<TcpListener>, u16)> {
    let broken = |_| fail("unavailable", "cannot open a preview listener");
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
            // The host has no IPv6 loopback.
            Err(_) => {}
        }
        for listener in &listeners {
            listener.set_nonblocking(true).map_err(broken)?;
        }
        return Ok((listeners, port));
    }
    Err(fail("unavailable", "cannot open a preview listener"))
}

impl Sites {
    pub(super) fn preview_open(
        self: &Arc<Self>,
        ctx: &Ctx,
        args: &Value,
        deadline: Deadline,
    ) -> Res<Value> {
        let id = site_id(args)?;
        let path = normalize_path(opt_arg(args, "path"));
        validate_published_path(&path).map_err(|e| fail("invalid_path", e.to_string()))?;
        let (revision, _slot) = self.open_local(ctx, id, deadline)?;
        let index = revision
            .find(&path)
            .ok_or_else(|| fail("asset_not_found", "the site has no such file"))?;
        // Load the first document now so failures reach the caller.
        self.asset(ctx, &revision, index, true, deadline)?;
        let (listeners, port) = bind()?;
        let token = random_id()?;
        let host = format!("127.0.0.1:{port}");
        let origin = format!("http://{host}");
        let base = format!("{origin}/{token}");
        let now = ctx.mono();
        let preview = Arc::new(Preview {
            id: random_id()?,
            origin,
            base,
            token,
            host,
            revision: Arc::clone(&revision),
            opened: now,
            expires: AtomicU64::new(now + TTL_MS),
            closed: AtomicBool::new(false),
            active: AtomicUsize::new(0),
            sites: Arc::downgrade(self),
            ctx: ctx.this.clone(),
        });
        let served = Arc::clone(&preview);
        std::thread::Builder::new()
            .name("ql-site-preview".into())
            .spawn(move || accept_loop(&served, &listeners))
            .map_err(|_| fail("unavailable", "cannot start the preview listener"))?;
        {
            let mut open = locked(&self.previews.open);
            while open.len() >= MAX_PREVIEWS {
                open.remove(0).closed.store(true, Ordering::Relaxed);
            }
            open.push(Arc::clone(&preview));
        }
        let mut view = preview.view(ctx);
        let entry = &revision.assets()[index].path;
        let start = if path == "/" && !entry[1..].contains('/') {
            "/"
        } else {
            entry.as_str()
        };
        view["url"] = json!(format!("{}{}", preview.base, encode_path(start)));
        view["path"] = json!(revision.assets()[index].path);
        Ok(view)
    }
}

fn alive(preview: &Preview) -> Option<Arc<Ctx>> {
    let ctx = preview.ctx.upgrade()?;
    let live = !preview.closed.load(Ordering::Relaxed)
        && !ctx.stopped.load(Ordering::Relaxed)
        && ctx.mono() < preview.expires.load(Ordering::Relaxed);
    live.then_some(ctx)
}

fn accept_loop(preview: &Arc<Preview>, listeners: &[TcpListener]) {
    while alive(preview).is_some() {
        let mut idle = true;
        for listener in listeners {
            let Ok((stream, from)) = listener.accept() else {
                continue;
            };
            idle = false;
            if !from.ip().is_loopback() || preview.active.load(Ordering::Relaxed) >= MAX_CONNECTIONS
            {
                continue;
            }
            preview.active.fetch_add(1, Ordering::Relaxed);
            let served = Arc::clone(preview);
            let spawned = std::thread::Builder::new()
                .name("ql-site-conn".into())
                .spawn(move || {
                    drop(handle(&served, stream));
                    served.active.fetch_sub(1, Ordering::Relaxed);
                });
            if spawned.is_err() {
                preview.active.fetch_sub(1, Ordering::Relaxed);
            }
        }
        if idle {
            std::thread::sleep(Duration::from_millis(15));
        }
    }
    preview.closed.store(true, Ordering::Relaxed);
}

struct Request {
    head_only: bool,
    target: String,
    range: Option<String>,
    referer: Option<String>,
}

fn read_head(ctx: &Ctx, stream: &mut TcpStream) -> Option<String> {
    let until = ctx.mono() + HEAD_TIMEOUT_MS;
    let mut data = Vec::new();
    let mut buf = [0_u8; 2048];
    while ctx.mono() < until && data.len() < MAX_HEAD {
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

fn parse_request(head: &str, host: &str) -> Result<Request, u16> {
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or("").split(' ');
    let (Some(method), Some(target), Some(version), None) =
        (first.next(), first.next(), first.next(), first.next())
    else {
        return Err(400);
    };
    if !version.starts_with("HTTP/1.") {
        return Err(400);
    }
    let mut seen_host = None;
    let mut range = None;
    let mut referer = None;
    for line in lines {
        let (name, value) = line.split_once(':').ok_or(400_u16)?;
        let value = value.trim();
        if name.eq_ignore_ascii_case("host") {
            if seen_host.replace(value).is_some() {
                return Err(400);
            }
        } else if name.eq_ignore_ascii_case("range") {
            range = Some(value.to_owned());
        } else if name.eq_ignore_ascii_case("referer") {
            referer = Some(value.to_owned());
        }
    }
    if !seen_host.is_some_and(|seen| seen.eq_ignore_ascii_case(host)) {
        return Err(421);
    }
    let head_only = match method {
        "GET" => false,
        "HEAD" => true,
        _ => return Err(405),
    };
    if !target.starts_with('/') || target.starts_with("//") {
        return Err(400);
    }
    Ok(Request {
        head_only,
        target: target.to_owned(),
        range,
        referer,
    })
}

fn referer_has_token(referer: Option<&str>, origin: &str, token: &str) -> bool {
    let Some(rest) = referer.and_then(|value| value.strip_prefix(origin)) else {
        return false;
    };
    let path = rest.split(['?', '#']).next().unwrap_or("");
    path == format!("/{token}") || path.starts_with(&format!("/{token}/"))
}

fn policy(origin: &str) -> String {
    format!(
        concat!(
            "sandbox allow-scripts; default-src 'none'; img-src {origin} data: blob:; ",
            "style-src {origin} 'unsafe-inline'; font-src {origin} data:; ",
            "media-src {origin}; frame-src {origin}; script-src {origin} 'unsafe-inline'; ",
            "connect-src 'none'; object-src 'none'; worker-src 'none'; ",
            "manifest-src 'none'; form-action 'none'; base-uri 'none'"
        ),
        origin = origin
    )
}

/// Maps a publisher-declared type to one safe to serve.
fn served_type(declared: &str) -> (&'static str, bool) {
    let essence = declared
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    const INLINE: &[&str] = &[
        "image/png",
        "image/jpeg",
        "image/gif",
        "image/webp",
        "image/avif",
        "image/bmp",
        "image/x-icon",
        "image/vnd.microsoft.icon",
        "image/svg+xml",
        "font/woff",
        "font/woff2",
        "font/ttf",
        "font/otf",
        "audio/mpeg",
        "audio/ogg",
        "audio/wav",
        "audio/mp4",
        "audio/flac",
        "audio/webm",
        "video/mp4",
        "video/webm",
        "video/ogg",
    ];
    match essence.as_str() {
        "text/html" => ("text/html; charset=utf-8", false),
        "text/css" => ("text/css; charset=utf-8", false),
        "application/json" | "application/xml" => ("text/plain; charset=utf-8", false),
        other if other.starts_with("text/") => ("text/plain; charset=utf-8", false),
        other => INLINE
            .iter()
            .find(|known| **known == other)
            .map_or(("application/octet-stream", true), |known| (*known, false)),
    }
}

/// Disables resource hints and refresh directives, which some engines act
/// on despite the content security policy.
fn defang(html: &[u8]) -> Vec<u8> {
    let mut out = html.to_vec();
    let lower = html.to_ascii_lowercase();
    let mut at = 0;
    let mut budget = html.len() * 4 + 65_536;
    while let Some(found) = lower[at..].iter().position(|&b| b == b'<') {
        let start = at + found + 1;
        at = start;
        let rest = &lower[start..];
        let named = |name: &[u8]| {
            rest.starts_with(name)
                && rest
                    .get(name.len())
                    .is_some_and(|b| b.is_ascii_whitespace() || *b == b'/')
        };
        let is_link = named(b"link");
        if !is_link && !named(b"meta") {
            continue;
        }
        let tag = tag_body(rest);
        if tag.len() > budget {
            // Pathological markup: stop scanning and disable every later tag.
            return disable_all(out, &lower, start);
        }
        budget -= tag.len();
        let has = |needle: &[u8]| tag.windows(needle.len()).any(|w| w == needle);
        let unsafe_tag = if is_link {
            has(b"&#")
                || has(b"connect")
                || has(b"fetch")
                || has(b"render")
                || has(b"load")
                || has(b"compression")
                || !(has(b"stylesheet") || has(b"icon"))
        } else {
            has(b"http-equiv") || has(b"referrer")
        };
        if unsafe_tag {
            // Leave an empty, inert element of the same length.
            out[start..start + 4].copy_from_slice(b"meta");
            out[start + 4..start + tag.len()].fill(b' ');
        }
    }
    out
}

fn disable_all(mut out: Vec<u8>, lower: &[u8], from: usize) -> Vec<u8> {
    for at in from..lower.len().saturating_sub(3) {
        if lower[at - 1] == b'<' && matches!(&lower[at..at + 4], b"link" | b"meta") {
            out[at..at + 4].copy_from_slice(b"x-ql");
        }
    }
    out
}

/// Returns a tag's bytes up to its closing `>`, honoring quoted values.
fn tag_body(rest: &[u8]) -> &[u8] {
    let mut quote = None;
    let mut after_equals = false;
    for (index, &b) in rest.iter().enumerate() {
        match quote {
            Some(q) if b == q => quote = None,
            Some(_) => {}
            None => match b {
                b'>' => return &rest[..index],
                b'"' | b'\'' if after_equals => {
                    quote = Some(b);
                    after_equals = false;
                }
                b'=' => after_equals = true,
                _ if b.is_ascii_whitespace() => {}
                _ => after_equals = false,
            },
        }
    }
    rest
}

fn parse_range(value: &str, size: usize) -> Option<(usize, usize)> {
    let (start, end) = value.strip_prefix("bytes=")?.split_once('-')?;
    if size == 0 {
        return None;
    }
    if start.is_empty() {
        let suffix: usize = end.parse().ok()?;
        return (suffix > 0).then(|| (size.saturating_sub(suffix), size - 1));
    }
    let start: usize = start.parse().ok()?;
    let end = if end.is_empty() {
        size - 1
    } else {
        end.parse::<usize>().ok()?.min(size - 1)
    };
    (start <= end).then_some((start, end))
}

struct Response<'a> {
    status: u16,
    mime: &'a str,
    extra: String,
    body: &'a [u8],
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        206 => "Partial Content",
        308 => "Permanent Redirect",
        400 => "Bad Request",
        404 => "Not Found",
        405 => "Method Not Allowed",
        410 => "Gone",
        416 => "Range Not Satisfiable",
        421 => "Misdirected Request",
        504 => "Gateway Timeout",
        _ => "Bad Gateway",
    }
}

fn respond(
    stream: &mut TcpStream,
    origin: &str,
    response: &Response<'_>,
    head_only: bool,
) -> std::io::Result<()> {
    let referrer = "unsafe-url";
    let head = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\n\
         Content-Security-Policy: {}\r\nX-Content-Type-Options: nosniff\r\n\
         Referrer-Policy: {referrer}\r\nX-DNS-Prefetch-Control: off\r\n\
         Cross-Origin-Opener-Policy: same-origin\r\n\
         Access-Control-Allow-Origin: *\r\n\
         Permissions-Policy: camera=(), microphone=(), geolocation=(), display-capture=(), \
         usb=(), payment=(), clipboard-read=(), clipboard-write=()\r\n\
         Cache-Control: no-store\r\nConnection: close\r\n{}\r\n",
        response.status,
        reason(response.status),
        response.mime,
        response.body.len(),
        policy(origin),
        response.extra,
    );
    stream.write_all(head.as_bytes())?;
    if !head_only {
        stream.write_all(response.body)?;
    }
    stream.flush()
}

fn plain(stream: &mut TcpStream, origin: &str, status: u16) -> std::io::Result<()> {
    let response = Response {
        status,
        mime: "text/plain; charset=utf-8",
        extra: String::new(),
        body: reason(status).as_bytes(),
    };
    respond(stream, origin, &response, false)
}

fn handle(preview: &Preview, mut stream: TcpStream) -> std::io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(Duration::from_millis(HEAD_TIMEOUT_MS)))?;
    stream.set_write_timeout(Some(Duration::from_secs(10)))?;
    let Some(ctx) = alive(preview) else {
        return Ok(());
    };
    let Some(head) = read_head(&ctx, &mut stream) else {
        return Ok(());
    };
    let origin = preview.origin.as_str();
    let request = match parse_request(&head, &preview.host) {
        Ok(request) => request,
        Err(status) => return plain(&mut stream, origin, status),
    };
    let raw = request.target.split(['?', '#']).next().unwrap_or("/");
    let token_prefix = format!("/{}", preview.token);
    let mut path_raw = if let Some(rest) = raw.strip_prefix(&token_prefix) {
        rest
    } else if referer_has_token(request.referer.as_deref(), origin, &preview.token) {
        raw
    } else {
        return plain(&mut stream, origin, 404);
    };
    if path_raw.is_empty() {
        path_raw = "/";
    }
    let Ok(path) = decode_path(path_raw) else {
        return plain(&mut stream, origin, 400);
    };
    if validate_published_path(&path).is_err() {
        return plain(&mut stream, origin, 400);
    }
    let mut revision = Arc::clone(&preview.revision);
    let Some(mut index) = revision.find(&path) else {
        let nested = format!("{path}/");
        if !path.ends_with('/') && revision.find(&nested).is_some() {
            let response = Response {
                status: 308,
                mime: "text/plain; charset=utf-8",
                extra: format!("Location: /{}{}\r\n", preview.token, encode_path(&nested)),
                body: b"",
            };
            return respond(&mut stream, origin, &response, request.head_only);
        }
        return plain(&mut stream, origin, 404);
    };
    let Some(sites) = preview.sites.upgrade() else {
        return Ok(());
    };
    let deadline = Deadline::after(&ctx, FETCH_TIMEOUT_MS);
    let mut fetched = sites.asset(&ctx, &revision, index, true, deadline);
    if matches!(&fetched, Err(error) if error.code == "stale") {
        // A visibility-only change keeps the same content.
        fetched = sites
            .resolve(&ctx, revision.signed.id(), deadline)
            .and_then(|next| {
                if next.body().manifest != revision.body().manifest {
                    sites.previews.close_site(&revision.id);
                    return Err(fail("stale", "the site changed"));
                }
                revision = next;
                index = revision
                    .find(&path)
                    .ok_or_else(|| fail("asset_not_found", "missing"))?;
                sites.asset(&ctx, &revision, index, true, deadline)
            });
    }
    let bytes = match fetched {
        Ok(bytes) => bytes,
        Err(error) => {
            let status = match error.code {
                "timeout" => 504,
                "not_found" | "unpublished" | "blocked" | "stale" => 410,
                _ => 502,
            };
            return plain(&mut stream, origin, status);
        }
    };
    if alive(preview).is_none() {
        return plain(&mut stream, origin, 410);
    }
    let (mime, download) = served_type(&revision.assets()[index].content_type);
    let cleaned;
    let body: &[u8] = if mime.starts_with("text/html") {
        cleaned = defang(&bytes);
        &cleaned
    } else {
        &bytes
    };
    let mut response = Response {
        status: 200,
        mime,
        extra: String::from("Accept-Ranges: bytes\r\n"),
        body,
    };
    if download {
        response
            .extra
            .push_str("Content-Disposition: attachment\r\n");
    }
    if let Some(range) = &request.range {
        let Some((start, end)) = parse_range(range, body.len()) else {
            return plain(&mut stream, origin, 416);
        };
        response.status = 206;
        response.extra.push_str(&format!(
            "Content-Range: bytes {start}-{end}/{}\r\n",
            body.len()
        ));
        response.body = &body[start..=end];
    }
    respond(&mut stream, origin, &response, request.head_only)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_must_match_exactly() {
        let host = "127.0.0.1:4000";
        let ok = "GET / HTTP/1.1\r\nHost: 127.0.0.1:4000";
        assert!(parse_request(ok, host).is_ok());
        for bad in [
            "GET / HTTP/1.1\r\nHost: abc.localhost:4000",
            "GET / HTTP/1.1\r\nHost: 127.0.0.1",
            "GET / HTTP/1.1",
        ] {
            assert_eq!(parse_request(bad, host).err(), Some(421));
        }
        let twice = "GET / HTTP/1.1\r\nHost: 127.0.0.1:4000\r\nhost: 127.0.0.1:4000";
        assert_eq!(parse_request(twice, host).err(), Some(400));
        let post = "POST / HTTP/1.1\r\nHost: 127.0.0.1:4000";
        assert_eq!(parse_request(post, host).err(), Some(405));
    }

    #[test]
    fn root_relative_assets_accept_the_page_token_referer() {
        let origin = "http://127.0.0.1:4000";
        let page = "http://127.0.0.1:4000/abc123/index.html";
        assert!(referer_has_token(Some(page), origin, "abc123"));
        assert!(!referer_has_token(
            Some("http://127.0.0.1:4000/other/index.html"),
            origin,
            "abc123"
        ));
        assert!(!referer_has_token(None, origin, "abc123"));
    }

    #[test]
    fn hints_are_disabled() {
        let html = b"<link rel=stylesheet href=a.css><LINK title='>' rel=preconnect href=//x>\
            <meta http-equiv=refresh content=0><meta charset=utf-8>";
        let out = String::from_utf8(defang(html)).unwrap_or_default();
        assert!(out.starts_with("<link rel=stylesheet"));
        assert_eq!(out.len(), html.len());
        assert!(!out.contains("preconnect") && !out.contains("refresh"));
        assert!(out.ends_with("<meta charset=utf-8>"));
    }

    #[test]
    fn ranges_and_types() {
        assert_eq!(parse_range("bytes=2-", 10), Some((2, 9)));
        assert_eq!(parse_range("bytes=-3", 10), Some((7, 9)));
        assert_eq!(parse_range("bytes=10-", 10), None);
        assert_eq!(
            served_type("application/pdf"),
            ("application/octet-stream", true)
        );
        assert_eq!(served_type("TEXT/HTML").0, "text/html; charset=utf-8");
    }
}
