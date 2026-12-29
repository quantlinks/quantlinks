// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! A client session over the local Unix carrier.

use std::io::{BufRead as _, BufReader, IoSliceMut, Read, Write};
use std::mem::MaybeUninit;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

use rustix::net::{RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, recvmsg};
use serde_json::{Value, json};

use crate::protocol::{Mark, Trust};
use crate::*;

/// Wall-clock seconds.
#[allow(
    clippy::disallowed_methods,
    reason = "live sessions check validity against wall time"
)]
#[must_use]
pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn timed(stream: UnixStream) -> Outcome<UnixStream> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(Duration::from_secs(30)))?;
    stream.set_write_timeout(Some(Duration::from_secs(30)))?;
    Ok(stream)
}

fn send_raw(stream: &mut UnixStream, body: &[u8]) -> Outcome<()> {
    let mut out = (body.len() as u32).to_be_bytes().to_vec();
    out.extend(body);
    Ok(stream.write_all(&out)?)
}

fn send(stream: &mut UnixStream, kind: &str, value: &Value) -> Outcome<()> {
    send_raw(stream, schema().encode(kind, value)?.as_bytes())
}

fn recv(stream: &mut UnixStream, kind: &str) -> Outcome<Value> {
    let mut prefix = [0; 4];
    stream.read_exact(&mut prefix)?;
    let mut body = vec![0; protocol::frame_length(&prefix, "control_frame")?];
    stream.read_exact(&mut body)?;
    schema().decode(kind, &body)
}

fn expect(value: Value, kind: &str) -> Outcome<Value> {
    if at(&value, "kind") == kind {
        Ok(value)
    } else {
        refuse(&format!(
            "expected {kind}, got {}",
            string(at(&value, "code")).or_else(|_| string(at(&value, "kind")))?
        ))
    }
}

fn line_call(path: &Path, request: &str) -> Outcome<Vec<u8>> {
    let mut stream = timed(UnixStream::connect(path)?)?;
    stream.write_all(format!("{request}\n").as_bytes())?;
    let mut line = Vec::new();
    BufReader::new(stream.take(8 << 20)).read_until(b'\n', &mut line)?;
    Ok(line)
}

fn handoff(control: &UnixStream) -> Outcome<UnixStream> {
    let mut marker = [0_u8; 1];
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut extra = RecvAncillaryBuffer::new(&mut space);
    let got = recvmsg(
        control,
        &mut [IoSliceMut::new(&mut marker)],
        &mut extra,
        RecvFlags::empty(),
    )
    .map_err(std::io::Error::from)?;
    ensure(got.bytes == 1, "missing handoff")?;
    let mut found = Vec::new();
    for message in extra.drain() {
        if let RecvAncillaryMessage::ScmRights(fds) = message {
            found.extend(fds);
        }
    }
    ensure(found.len() == 1, "expected one descriptor")?;
    timed(UnixStream::from(found.swap_remove(0)))
}

/// Path of a node's local line-oriented endpoint.
#[must_use]
pub fn endpoint(state: &Path, role: &str) -> PathBuf {
    state.join(format!("netd-{role}")).with_extension("sock")
}

/// One request to the owner administration endpoint.
pub fn admin(state: &Path, request: &Value) -> Outcome<Value> {
    let reply: Value = serde_json::from_slice(&line_call(
        &endpoint(state, "access-admin"),
        &request.to_string(),
    )?)?;
    ensure(
        at(&reply, "kind") != "error",
        &format!("admin refused: {reply}"),
    )?;
    Ok(reply)
}

fn pairing(state: &Path, request: &Value) -> Outcome<Value> {
    let encoded = schema().encode("PairingClientRequest", request)?;
    let line = line_call(&endpoint(state, "access-pairing"), &encoded)?;
    schema().decode("PairingClientResponse", &line)
}

/// A pairing request awaiting the owner.
#[derive(Debug)]
pub struct Pairing {
    state: PathBuf,
    pending: Value,
    owner: Vec<u8>,
}

impl Pairing {
    /// Asks a node for access. `owner` is the owner key the user trusts.
    pub fn begin(state: &Path, app: &Signer, owner: &[u8], label: &str) -> Outcome<Self> {
        let nonce = json!(net_crypto::random_array::<24>()?);
        let request = json!({"method": "begin", "request": {"label": label, "client": app.public(), "nonce": nonce}});
        let pending = at(&expect(pairing(state, &request)?, "pending")?, "pending").clone();
        let ceremony = at(&pending, "ceremony");
        let transcript = at(ceremony, "transcript");
        ensure(
            field(transcript, "client")? == app.public()
                && field(transcript, "server")? == owner
                && *at(transcript, "client_nonce") == nonce
                && *text(ceremony, "authenticating_string")? == protocol::pairing_code(transcript)?,
            "pairing ceremony mismatch",
        )?;
        Ok(Self {
            state: state.into(),
            pending,
            owner: owner.into(),
        })
    }

    /// Six-digit code to compare with the owner.
    #[must_use]
    pub fn code(&self) -> &str {
        at(at(&self.pending, "ceremony"), "authenticating_string")
            .as_str()
            .unwrap_or_default()
    }

    /// The request as the owner sees it.
    #[must_use]
    pub fn pending(&self) -> &Value {
        &self.pending
    }

    /// Returns credentials once the owner approved.
    pub fn poll(&self) -> Outcome<Option<Credentials>> {
        let reply = pairing(
            &self.state,
            &json!({"method": "poll", "id": at(&self.pending, "id")}),
        )?;
        if at(&reply, "kind") == "pending" {
            return Ok(None);
        }
        let grant = at(&expect(reply, "approved")?, "grant").clone();
        let body = at(&grant, "body");
        ensure(
            at(body, "pairing_id") == at(&self.pending, "id")
                && at(body, "subject")
                    == at(at(at(&self.pending, "ceremony"), "transcript"), "client"),
            "grant is for another pairing",
        )?;
        Credentials::new(&grant, &self.owner).map(Some)
    }
}

/// A verified grant and the revocation history seen with it.
#[derive(Debug, Clone)]
pub struct Credentials {
    trust: Trust,
    mark: Mark,
    subject: Vec<u8>,
}

impl Credentials {
    /// Verifies a grant issued by `owner`.
    pub fn new(grant: &Value, owner: &[u8]) -> Outcome<Self> {
        let grant = schema().normalize("Grant", grant)?;
        let body = at(&grant, "body");
        Ok(Self {
            trust: Trust {
                owner: owner.into(),
                service: field(body, "server")?,
                grant: protocol::grant(&grant, owner, now())?,
            },
            mark: Mark::default(),
            subject: field(body, "subject")?,
        })
    }

    /// Identifier of the grant.
    #[must_use]
    pub fn grant_id(&self) -> &str {
        &self.trust.grant
    }

    /// The service key the grant is bound to.
    #[must_use]
    pub fn service(&self) -> &[u8] {
        &self.trust.service
    }

    /// Highest revocation epoch seen.
    #[must_use]
    pub fn epoch(&self) -> u64 {
        self.mark.epoch
    }

    fn observe(&mut self, notice: &Value, binding: &[u8]) -> Outcome<()> {
        let body = self.mark.observe(&self.trust, notice, binding)?;
        ensure(!flag(&body, "revoked")?, "revoked")
    }
}

fn hello(credentials: &Credentials) -> Outcome<Value> {
    let mut offered = list(schema().registry("capabilities"))?.to_vec();
    offered.push(json!("conformance-unknown"));
    Ok(json!({
        "version": schema().registry("version"), "grant_id": credentials.trust.grant,
        "subject": credentials.subject, "client_nonce": net_crypto::random_array::<24>()?,
        "capabilities": offered,
    }))
}

/// Whether the node refuses a handshake for another protocol version.
pub fn refuses_version(control: &Path, credentials: &Credentials, version: u16) -> Outcome<bool> {
    let mut stream = timed(UnixStream::connect(control)?)?;
    let mut opening = hello(credentials)?;
    opening["version"] = json!(version);
    send(&mut stream, "ClientHello", &opening)?;
    Ok(recv(&mut stream, "ServerChallenge").is_err())
}

/// An authenticated control session.
#[derive(Debug)]
pub struct Session<'a> {
    stream: UnixStream,
    app: &'a Signer,
    credentials: Credentials,
    binding: [u8; 48],
    agreed: Vec<Value>,
}

/// A reserved, single-use data channel.
#[derive(Debug)]
pub struct Reserved {
    stream: UnixStream,
    ticket: Value,
}

impl<'a> Session<'a> {
    /// Opens a session. A refusal updates `credentials` with what it learned.
    pub fn connect(
        control: &Path,
        app: &'a Signer,
        credentials: &mut Credentials,
    ) -> Outcome<Self> {
        let mut stream = timed(UnixStream::connect(control)?)?;
        let opening = hello(credentials)?;
        send(&mut stream, "ClientHello", &opening)?;
        let challenge = recv(&mut stream, "ServerChallenge")?;
        ensure(
            field(&challenge, "owner")? == credentials.trust.owner
                && field(&challenge, "server")? == credentials.trust.service,
            "unexpected server",
        )?;
        let message = protocol::proof_message(&opening, &challenge, None)?;
        let agreed = list(at(&challenge, "capabilities"))?.to_vec();
        ensure(
            agreed.contains(&json!("revocation-epoch")),
            "node lacks revocation epochs",
        )?;
        let binding = protocol::session_binding(&message, None)?;
        send(
            &mut stream,
            "ClientProof",
            &json!({"signature": app.sign(&message)?}),
        )?;
        let welcome = recv(&mut stream, "Welcome")?;
        credentials.observe(at(&welcome, "epoch"), &binding)?;
        ensure(
            !text(&welcome, "session_id")?.is_empty(),
            "handshake refused",
        )?;
        Ok(Self {
            stream,
            app,
            credentials: credentials.clone(),
            binding,
            agreed,
        })
    }

    /// Negotiated capabilities.
    #[must_use]
    pub fn capabilities(&self) -> Vec<&str> {
        self.agreed.iter().filter_map(Value::as_str).collect()
    }

    /// Credentials with the epochs seen on this session.
    #[must_use]
    pub fn credentials(&self) -> &Credentials {
        &self.credentials
    }

    /// Sends a request exactly as given, bypassing local schema checks.
    pub fn send_unchecked(&mut self, body: &[u8]) -> Outcome<Value> {
        send_raw(&mut self.stream, body)?;
        recv(&mut self.stream, "Response")
    }

    fn exchange(&mut self, request: &Value) -> Outcome<Value> {
        send(&mut self.stream, "Request", request)?;
        let reply = recv(&mut self.stream, "Response")?;
        if at(&reply, "kind") == "epoch-notice" {
            self.credentials
                .observe(at(&reply, "notice"), &self.binding)?;
        }
        Ok(reply)
    }

    /// Sends a request and requires one kind of response.
    pub fn call(&mut self, request: &Value, kind: &str) -> Outcome<Value> {
        let reply = self.exchange(request)?;
        if matches!(
            at(&reply, "kind").as_str(),
            Some("ticket" | "service-ticket")
        ) {
            drop(self.stream.shutdown(std::net::Shutdown::Both));
            return refuse("unexpected ticket");
        }
        expect(reply, kind)
    }

    /// Returns the error code a request produces.
    pub fn refused(&mut self, request: &Value) -> Outcome<String> {
        Ok(text(&self.call(request, "error")?, "code")?.to_owned())
    }

    fn reserve(&mut self, request: &Value, family: &str) -> Outcome<Reserved> {
        let reply = self.exchange(request)?;
        let reply = expect(
            reply,
            if family == "stream" {
                "service-ticket"
            } else {
                "ticket"
            },
        )?;
        let stream = handoff(&self.stream)?;
        let ticket = json!({"kind": family, "ticket": at(&reply, "ticket")});
        let (_, inner) = protocol::ticket(&ticket, &self.credentials.trust.service, now())?;
        ensure(
            *text(inner, "grant_id")? == self.credentials.trust.grant
                && field(inner, "subject")? == self.app.public()
                && ["object_id", "mailbox", "length", "offset", "service_id"]
                    .iter()
                    .all(|k| {
                        request
                            .get(k)
                            .is_none_or(|v| v == at(inner, k) || (*k == "length" && *v == 0))
                    }),
            "ticket does not match the request",
        )?;
        Ok(Reserved { stream, ticket })
    }

    fn open(&mut self, reserved: Reserved) -> Outcome<(UnixStream, [u8; 48], u64, u64)> {
        let Reserved { mut stream, ticket } = reserved;
        let challenge = recv(&mut stream, "StreamChallenge")?;
        let message = protocol::data_message(&challenge, &ticket, None, true)?;
        send(
            &mut stream,
            "DataProof",
            &json!({"ticket": ticket, "epochs": true, "signature": self.app.sign(&message)?}),
        )?;
        let binding = digest(&message)?;
        let notice = expect(recv(&mut stream, "DataReply")?, "epoch")?;
        self.credentials.observe(at(&notice, "notice"), &binding)?;
        let ready = expect(recv(&mut stream, "DataReply")?, "ready")?;
        Ok((
            stream,
            binding,
            num(&ready, "offset")?,
            num(&ready, "length")?,
        ))
    }

    /// Uploads a container and returns its summary.
    pub fn upload(&mut self, container: &[u8], mailbox: &str) -> Outcome<Value> {
        let header = content::Header::object(container, now())?;
        let reserved = self.reserve(
            &json!({"method": "request-write", "object_id": b64(&header.id), "mailbox": mailbox, "length": container.len()}),
            "transfer",
        )?;
        let (mut stream, _, offset, length) = self.open(reserved)?;
        ensure(offset + length == container.len() as u64, "range mismatch")?;
        stream.write_all(&container[offset as usize..])?;
        let stored = expect(recv(&mut stream, "DataReply")?, "stored")?;
        ensure(
            field(at(&stored, "summary"), "id")? == header.id,
            "stored another object",
        )?;
        Ok(at(&stored, "summary").clone())
    }

    /// Reserves a read of one byte range. Zero length means the remainder.
    pub fn reserve_read(
        &mut self,
        id: &[u8],
        mailbox: &str,
        offset: u64,
        length: u64,
    ) -> Outcome<Reserved> {
        self.reserve(
            &json!({"method": "request-read", "object_id": b64(id), "mailbox": mailbox, "offset": offset, "length": length}),
            "transfer",
        )
    }

    /// Performs a reserved read.
    pub fn read(&mut self, reserved: Reserved) -> Outcome<Vec<u8>> {
        let inner = at(&reserved.ticket, "ticket");
        let wanted = (num(inner, "offset")?, num(inner, "length")?);
        let (mut stream, binding, offset, length) = self.open(reserved)?;
        ensure((offset, length) == wanted, "range mismatch")?;
        let segment = schema().limit("transfer_segment")? as usize;
        let mut out = vec![0; length as usize];
        for part in out.chunks_mut(segment) {
            let mut marker = [0];
            stream.read_exact(&mut marker)?;
            if marker[0] == 1 {
                let notice = expect(recv(&mut stream, "DataReply")?, "epoch")?;
                self.credentials.observe(at(&notice, "notice"), &binding)?;
            }
            ensure(marker[0] == 0, "unexpected segment")?;
            stream.read_exact(part)?;
        }
        Ok(out)
    }

    /// Opens an echo or relay service stream and exchanges one message.
    pub fn echo(&mut self, service: &str, payload: &[u8]) -> Outcome<Vec<u8>> {
        let reserved = self.reserve(
            &json!({"method": "open-service", "service_id": service}),
            "stream",
        )?;
        let (mut stream, ..) = self.open(reserved)?;
        send(
            &mut stream,
            "StreamFrame",
            &json!({"kind": "data", "data": b64(payload)}),
        )?;
        let reply = expect(recv(&mut stream, "StreamFrame")?, "data")?;
        send(&mut stream, "StreamFrame", &json!({"kind": "close"}))?;
        expect(recv(&mut stream, "StreamFrame")?, "close")?;
        field(&reply, "data")
    }

    /// Ends the session.
    pub fn close(mut self) -> Outcome<()> {
        self.call(&json!({"method": "close"}), "closed").map(drop)
    }
}
