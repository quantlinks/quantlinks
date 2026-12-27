// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Mutually authenticated QUIC fast-path handshake over `net-transport-io`.

use alloc::string::ToString;
use alloc::vec::Vec;
use core::net::SocketAddr;

use net_crypto::{SignatureKeyPair, random_array};
use net_transport_io::{Bytes, LiveConnection, LiveEndpoint};
use net_transport_proto::Plane;

use crate::auth::{
    AUTH_DOMAIN, AuthTranscript, CHANNEL_BINDING_BYTES, CHANNEL_BINDING_LABEL, FastPathError,
    MAX_AUTH_MESSAGE_BYTES, NONCE_BYTES, SESSION_ID_BYTES, sign_transcript, verify_transcript,
};

const CLIENT_HELLO_MAGIC: &[u8; 4] = b"QFH1";
const SERVER_HELLO_MAGIC: &[u8; 4] = b"QFS1";
const CLIENT_AUTH_MAGIC: &[u8; 4] = b"QFC1";
const SERVER_AUTH_MAGIC: &[u8; 4] = b"QFA1";
const CLIENT_PROOF_LABEL: &[u8] = b"client-hello";
const SERVER_COMPLETE_LABEL: &[u8] = b"server-complete";

/// Result of a mutually authenticated fast-path handshake.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthHandshake {
    /// Session stream identifier chosen by the initiator.
    pub session: [u8; SESSION_ID_BYTES],
    /// Authenticated peer ML-DSA-87 public key bytes.
    pub peer_public_key: Vec<u8>,
    /// Full transcript bound into both signatures.
    pub transcript: AuthTranscript,
}

/// Initiates a QUIC connection and performs the mutually authenticated
/// handshake on the control stream.
///
/// # Errors
///
/// Returns a transport, encoding, or authentication error.
pub async fn dial_authenticated(
    endpoint: &LiveEndpoint,
    remote: SocketAddr,
    server_name: &str,
    identity: &SignatureKeyPair,
) -> Result<(LiveConnection, AuthHandshake), FastPathError> {
    let connection = endpoint
        .connect(remote, server_name)
        .await
        .map_err(|error| FastPathError::Transport(error.to_string()))?;
    let channel_binding = export_channel_binding(&connection)?;
    let session: [u8; SESSION_ID_BYTES] = random_array::<SESSION_ID_BYTES>()
        .map_err(|error| FastPathError::Crypto(error.to_string()))?;
    let client_nonce: [u8; NONCE_BYTES] =
        random_array::<NONCE_BYTES>().map_err(|error| FastPathError::Crypto(error.to_string()))?;
    let client_public_key = identity.public_key().as_bytes().to_vec();
    let client_proof = {
        let mut message = Vec::new();
        message.extend_from_slice(AUTH_DOMAIN);
        message.extend_from_slice(CLIENT_PROOF_LABEL);
        message.extend_from_slice(&session);
        message.extend_from_slice(&client_nonce);
        message.extend_from_slice(&client_public_key);
        message.extend_from_slice(&channel_binding);
        sign_transcript(identity, &message)?
    };
    let client_hello = encode_hello(
        CLIENT_HELLO_MAGIC,
        &session,
        &client_nonce,
        &client_public_key,
        &client_proof,
    );
    {
        let mut stream = connection
            .open_bi()
            .await
            .map_err(|error| FastPathError::Transport(error.to_string()))?;
        stream
            .write_all(&client_hello)
            .await
            .map_err(|error| FastPathError::Transport(error.to_string()))?;
        stream
            .finish()
            .map_err(|error| FastPathError::Transport(error.to_string()))?;
        let response = stream
            .read_to_end(MAX_AUTH_MESSAGE_BYTES)
            .await
            .map_err(|error| FastPathError::Transport(error.to_string()))?;
        let server_hello = decode_hello(&response, SERVER_HELLO_MAGIC)?;
        if server_hello.session != session {
            return Err(FastPathError::AuthenticationFailed);
        }
        let transcript = AuthTranscript {
            client_nonce,
            server_nonce: server_hello.nonce,
            client_public_key,
            server_public_key: server_hello.public_key,
        };
        let encoded = transcript.encode_with_channel_binding(&channel_binding);
        verify_transcript(
            &transcript.server_public_key,
            &encoded,
            &server_hello.signature,
        )?;
        let client_auth = sign_transcript(identity, &encoded)?;
        let mut auth_stream = connection
            .open_bi()
            .await
            .map_err(|error| FastPathError::Transport(error.to_string()))?;
        let mut message = Vec::new();
        message.extend_from_slice(CLIENT_AUTH_MAGIC);
        put_bytes(&mut message, &client_auth);
        auth_stream
            .write_all(&message)
            .await
            .map_err(|error| FastPathError::Transport(error.to_string()))?;
        auth_stream
            .finish()
            .map_err(|error| FastPathError::Transport(error.to_string()))?;
        let completion = auth_stream
            .read_to_end(MAX_AUTH_MESSAGE_BYTES)
            .await
            .map_err(|error| FastPathError::Transport(error.to_string()))?;
        verify_server_completion(&completion, &transcript.server_public_key, &encoded)?;
        Ok((
            connection,
            AuthHandshake {
                session,
                peer_public_key: transcript.server_public_key.clone(),
                transcript,
            },
        ))
    }
}

/// Accepts an authenticated QUIC connection and completes the peer handshake.
///
/// # Errors
///
/// Returns a transport, encoding, or authentication error.
pub async fn accept_authenticated(
    connection: &LiveConnection,
    identity: &SignatureKeyPair,
) -> Result<AuthHandshake, FastPathError> {
    let mut stream = connection
        .accept_bi()
        .await
        .map_err(|error| FastPathError::Transport(error.to_string()))?;
    let request = stream
        .read_to_end(MAX_AUTH_MESSAGE_BYTES)
        .await
        .map_err(|error| FastPathError::Transport(error.to_string()))?;
    let channel_binding = export_channel_binding(connection)?;
    let client_hello = decode_hello(&request, CLIENT_HELLO_MAGIC)?;
    let mut proof = Vec::new();
    proof.extend_from_slice(AUTH_DOMAIN);
    proof.extend_from_slice(CLIENT_PROOF_LABEL);
    proof.extend_from_slice(&client_hello.session);
    proof.extend_from_slice(&client_hello.nonce);
    proof.extend_from_slice(&client_hello.public_key);
    proof.extend_from_slice(&channel_binding);
    verify_transcript(&client_hello.public_key, &proof, &client_hello.signature)?;
    let server_nonce: [u8; NONCE_BYTES] =
        random_array::<NONCE_BYTES>().map_err(|error| FastPathError::Crypto(error.to_string()))?;
    let server_public_key = identity.public_key().as_bytes().to_vec();
    let transcript = AuthTranscript {
        client_nonce: client_hello.nonce,
        server_nonce,
        client_public_key: client_hello.public_key.clone(),
        server_public_key,
    };
    let encoded = transcript.encode_with_channel_binding(&channel_binding);
    let server_signature = sign_transcript(identity, &encoded)?;
    let server_hello = encode_hello(
        SERVER_HELLO_MAGIC,
        &client_hello.session,
        &server_nonce,
        &transcript.server_public_key,
        &server_signature,
    );
    stream
        .write_all(&server_hello)
        .await
        .map_err(|error| FastPathError::Transport(error.to_string()))?;
    stream
        .finish()
        .map_err(|error| FastPathError::Transport(error.to_string()))?;

    let mut auth_stream = connection
        .accept_bi()
        .await
        .map_err(|error| FastPathError::Transport(error.to_string()))?;
    let auth_message = auth_stream
        .read_to_end(MAX_AUTH_MESSAGE_BYTES)
        .await
        .map_err(|error| FastPathError::Transport(error.to_string()))?;
    let magic = auth_message
        .get(..4)
        .ok_or(FastPathError::InvalidEncoding("truncated client auth"))?;
    if magic != CLIENT_AUTH_MAGIC {
        return Err(FastPathError::InvalidEncoding("invalid client auth magic"));
    }
    let (client_signature, used) = read_bytes(&auth_message, 4)?;
    if 4_usize.saturating_add(used) != auth_message.len() {
        return Err(FastPathError::InvalidEncoding("trailing client auth bytes"));
    }
    verify_transcript(&transcript.client_public_key, &encoded, &client_signature)?;
    let completion = encode_server_completion(identity, &encoded)?;
    auth_stream
        .write_all(&completion)
        .await
        .map_err(|error| FastPathError::Transport(error.to_string()))?;
    auth_stream
        .finish()
        .map_err(|error| FastPathError::Transport(error.to_string()))?;
    Ok(AuthHandshake {
        session: client_hello.session,
        peer_public_key: transcript.client_public_key.clone(),
        transcript,
    })
}

fn export_channel_binding(
    connection: &LiveConnection,
) -> Result<[u8; CHANNEL_BINDING_BYTES], FastPathError> {
    let mut binding = [0_u8; CHANNEL_BINDING_BYTES];
    connection
        .export_keying_material(&mut binding, CHANNEL_BINDING_LABEL, AUTH_DOMAIN)
        .map_err(|error| FastPathError::Transport(error.to_string()))?;
    Ok(binding)
}

fn encode_server_completion(
    identity: &SignatureKeyPair,
    encoded_transcript: &[u8],
) -> Result<Vec<u8>, FastPathError> {
    let mut signed = Vec::new();
    signed.extend_from_slice(AUTH_DOMAIN);
    signed.extend_from_slice(SERVER_COMPLETE_LABEL);
    signed.extend_from_slice(encoded_transcript);
    let signature = sign_transcript(identity, &signed)?;
    let mut message = Vec::new();
    message.extend_from_slice(SERVER_AUTH_MAGIC);
    put_bytes(&mut message, &signature);
    Ok(message)
}

fn verify_server_completion(
    message: &[u8],
    server_public_key: &[u8],
    encoded_transcript: &[u8],
) -> Result<(), FastPathError> {
    let magic = message
        .get(..4)
        .ok_or(FastPathError::InvalidEncoding("truncated server auth"))?;
    if magic != SERVER_AUTH_MAGIC {
        return Err(FastPathError::InvalidEncoding("invalid server auth magic"));
    }
    let (signature, used) = read_bytes(message, 4)?;
    if 4_usize.saturating_add(used) != message.len() {
        return Err(FastPathError::InvalidEncoding("trailing server auth bytes"));
    }
    let mut signed = Vec::new();
    signed.extend_from_slice(AUTH_DOMAIN);
    signed.extend_from_slice(SERVER_COMPLETE_LABEL);
    signed.extend_from_slice(encoded_transcript);
    verify_transcript(server_public_key, &signed, &signature)
}

/// Sends one encrypted QUIC datagram on an authenticated fast path without
/// copying an already-owned `Bytes` payload.
///
/// # Errors
///
/// Returns a transport error if the datagram cannot be sent.
pub async fn send_authenticated_datagram_bytes(
    connection: &LiveConnection,
    payload: Bytes,
) -> Result<(), FastPathError> {
    connection
        .send_datagram_bytes(payload)
        .await
        .map_err(|error| FastPathError::Transport(error.to_string()))
}

/// Sends one encrypted QUIC datagram on an authenticated fast path.
///
/// # Errors
///
/// Returns a transport error if the datagram cannot be sent.
pub async fn send_authenticated_datagram(
    connection: &LiveConnection,
    payload: &[u8],
) -> Result<(), FastPathError> {
    send_authenticated_datagram_bytes(connection, Bytes::copy_from_slice(payload)).await
}

/// Receives one encrypted QUIC datagram from an authenticated fast path as
/// `Bytes` without copying.
///
/// # Errors
///
/// Returns a transport error if the datagram cannot be received.
pub async fn read_authenticated_datagram_bytes(
    connection: &LiveConnection,
) -> Result<Bytes, FastPathError> {
    connection
        .read_datagram_bytes()
        .await
        .map_err(|error| FastPathError::Transport(error.to_string()))
}

/// Receives one encrypted QUIC datagram from an authenticated fast path.
///
/// # Errors
///
/// Returns a transport error if the datagram cannot be received.
pub async fn read_authenticated_datagram(
    connection: &LiveConnection,
) -> Result<Vec<u8>, FastPathError> {
    Ok(read_authenticated_datagram_bytes(connection)
        .await?
        .to_vec())
}

struct Hello {
    session: [u8; SESSION_ID_BYTES],
    nonce: [u8; NONCE_BYTES],
    public_key: Vec<u8>,
    signature: Vec<u8>,
}

fn encode_hello(
    magic: &[u8; 4],
    session: &[u8; SESSION_ID_BYTES],
    nonce: &[u8; NONCE_BYTES],
    public_key: &[u8],
    signature: &[u8],
) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(magic);
    out.extend_from_slice(session);
    out.extend_from_slice(nonce);
    put_bytes(&mut out, public_key);
    put_bytes(&mut out, signature);
    out
}

fn decode_hello(bytes: &[u8], magic: &[u8; 4]) -> Result<Hello, FastPathError> {
    if bytes.len() > MAX_AUTH_MESSAGE_BYTES {
        return Err(FastPathError::InvalidEncoding("hello exceeds size limit"));
    }
    let actual = bytes
        .get(..4)
        .ok_or(FastPathError::InvalidEncoding("truncated hello magic"))?;
    if actual != magic {
        return Err(FastPathError::InvalidEncoding("invalid hello magic"));
    }
    let session: [u8; SESSION_ID_BYTES] = bytes
        .get(4..20)
        .ok_or(FastPathError::InvalidEncoding("missing hello session"))?
        .try_into()
        .map_err(|_| FastPathError::InvalidEncoding("truncated hello session"))?;
    let nonce: [u8; NONCE_BYTES] = bytes
        .get(20..52)
        .ok_or(FastPathError::InvalidEncoding("missing hello nonce"))?
        .try_into()
        .map_err(|_| FastPathError::InvalidEncoding("truncated hello nonce"))?;
    let (public_key, used_key) = read_bytes(bytes, 52)?;
    let (signature, used_signature) = read_bytes(bytes, 52_usize.saturating_add(used_key))?;
    if 52_usize
        .saturating_add(used_key)
        .saturating_add(used_signature)
        != bytes.len()
    {
        return Err(FastPathError::InvalidEncoding("trailing hello bytes"));
    }
    Ok(Hello {
        session,
        nonce,
        public_key,
        signature,
    })
}

fn put_bytes(out: &mut Vec<u8>, bytes: &[u8]) {
    let length = u32::try_from(bytes.len()).unwrap_or(u32::MAX);
    out.extend_from_slice(&length.to_be_bytes());
    out.extend_from_slice(bytes);
}

fn read_bytes(bytes: &[u8], offset: usize) -> Result<(Vec<u8>, usize), FastPathError> {
    let length_bytes: [u8; 4] = bytes
        .get(offset..offset.saturating_add(4))
        .ok_or(FastPathError::InvalidEncoding("missing field length"))?
        .try_into()
        .map_err(|_| FastPathError::InvalidEncoding("truncated field length"))?;
    let length = usize::try_from(u32::from_be_bytes(length_bytes))
        .map_err(|_| FastPathError::InvalidEncoding("field length overflow"))?;
    let start = offset.saturating_add(4);
    let end = start
        .checked_add(length)
        .ok_or(FastPathError::InvalidEncoding("field length overflow"))?;
    if end > MAX_AUTH_MESSAGE_BYTES {
        return Err(FastPathError::InvalidEncoding("field exceeds size limit"));
    }
    let value = bytes
        .get(start..end)
        .ok_or(FastPathError::InvalidEncoding("truncated field"))?
        .to_vec();
    Ok((value, 4_usize.saturating_add(length)))
}

/// Returns whether a connection negotiated the fast-path data plane.
#[must_use]
pub fn uses_fast_data_plane(connection: &LiveConnection) -> bool {
    connection.plane() == Plane::VpnDatagrams || connection.plane() == Plane::Blobs
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::arithmetic_side_effects,
        clippy::expect_used,
        clippy::unwrap_used,
        reason = "live fast-path test uses loopback certs, fixed identities, and checked fixtures"
    )]

    use core::net::{Ipv4Addr, SocketAddr};

    use net_crypto::identity_from_seed;
    use net_transport_io::{
        build_client_config, build_server_config, root_store_from_certificates,
    };
    use net_transport_proto::TransportTuning;
    use noq::rustls::pki_types::PrivatePkcs8KeyDer;

    use super::*;

    fn loopback() -> SocketAddr {
        SocketAddr::from((Ipv4Addr::LOCALHOST, 0))
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn authenticates_identities_and_exchanges_datagram() {
        let cert =
            rcgen::generate_simple_self_signed(vec![String::from("quantlinks.test")]).unwrap();
        let cert_der = cert.cert.der().clone();
        let key = PrivatePkcs8KeyDer::from(cert.signing_key.serialize_der());
        let server_config = build_server_config(
            vec![cert_der.clone()],
            key.into(),
            &[Plane::VpnDatagrams],
            &TransportTuning::default(),
        )
        .unwrap();
        let roots = root_store_from_certificates(&[cert_der]).unwrap();
        let client_config =
            build_client_config(roots, &[Plane::VpnDatagrams], &TransportTuning::default())
                .unwrap();
        let server =
            LiveEndpoint::server(loopback(), server_config, &[Plane::VpnDatagrams]).unwrap();
        let client =
            LiveEndpoint::client(loopback(), client_config, &[Plane::VpnDatagrams]).unwrap();
        let address = server.local_addr().unwrap();
        let server_identity = identity_from_seed(&[3_u8; 32]).unwrap();
        let client_identity = identity_from_seed(&[4_u8; 32]).unwrap();
        let expected_server_key = server_identity.public_key().as_bytes().to_vec();
        let expected_client_key = client_identity.public_key().as_bytes().to_vec();
        let (done_tx, done_rx) = tokio::sync::oneshot::channel::<()>();

        let server_task = tokio::spawn(async move {
            let connection = server.accept().await.unwrap();
            let auth = accept_authenticated(&connection, &server_identity)
                .await
                .unwrap();
            assert_eq!(auth.peer_public_key, expected_client_key);
            let datagram = read_authenticated_datagram(&connection).await.unwrap();
            assert_eq!(datagram, b"vpn-datagram");
            send_authenticated_datagram(&connection, b"vpn-echo")
                .await
                .unwrap();
            let _signal = done_rx.await;
            auth
        });
        let (connection, auth) =
            dial_authenticated(&client, address, "quantlinks.test", &client_identity)
                .await
                .unwrap();
        assert_eq!(auth.peer_public_key, expected_server_key);
        assert!(uses_fast_data_plane(&connection));
        send_authenticated_datagram(&connection, b"vpn-datagram")
            .await
            .unwrap();
        let echo = read_authenticated_datagram(&connection).await.unwrap();
        assert_eq!(echo, b"vpn-echo");
        let _signal = done_tx.send(());
        let server_auth = server_task.await.unwrap();
        assert_eq!(server_auth.session, auth.session);
        assert_eq!(server_auth.transcript, auth.transcript);
        let client_binding = export_channel_binding(&connection).unwrap();
        assert_eq!(
            server_auth
                .transcript
                .encode_with_channel_binding(&client_binding),
            auth.transcript.encode_with_channel_binding(&client_binding)
        );
        assert_ne!(
            auth.transcript.encode(),
            auth.transcript.encode_with_channel_binding(&client_binding)
        );
    }
}
