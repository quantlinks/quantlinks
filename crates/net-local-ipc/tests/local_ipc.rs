// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Cross-platform local IPC tests: endpoint construction, peer validator
//! rejection matrix, and a real socket/pipe client-server round trip.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert deterministic local IPC and peer-credential fixtures"
)]

use core::sync::atomic::{AtomicU64, Ordering};
use std::path::PathBuf;

use net_local_ipc::{
    LocalConnection, LocalEndpoint, LocalIpcError, LocalListener, PeerCredentials, PeerValidator,
};

/// Static test sequence to avoid endpoint collisions between tests.
static NEXT_SEQ: AtomicU64 = AtomicU64::new(0);

/// Creates a unique endpoint for this test process/platform.
fn test_endpoint(tag: &str) -> (LocalEndpoint, Option<PathBuf>) {
    let seq = NEXT_SEQ.fetch_add(1, Ordering::Relaxed);
    #[cfg(unix)]
    {
        let dir = std::env::temp_dir().join(format!(
            "quantlinks-local-ipc-{}-{seq}-{tag}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("netd.sock");
        (LocalEndpoint::new(path.display().to_string()), Some(dir))
    }
    #[cfg(not(unix))]
    {
        (
            LocalEndpoint::new(format!(
                "quantlinks-local-ipc-{}-{seq}-{tag}",
                std::process::id()
            )),
            None,
        )
    }
}

#[test]
fn peer_validator_rejects_unauthorized_and_missing_credentials() {
    let validator = PeerValidator::new(Some(1000), Some(42), true, true);
    assert_eq!(validator.expected_uid(), Some(1000));
    assert_eq!(validator.expected_pid(), Some(42));
    assert!(
        validator
            .validate(&PeerCredentials::new(Some(1000), Some(42)))
            .is_ok()
    );
    assert_eq!(
        validator
            .validate(&PeerCredentials::new(None, None))
            .unwrap_err(),
        LocalIpcError::UnauthenticatedPeer
    );
    assert!(matches!(
        validator.validate(&PeerCredentials::new(Some(1001), Some(42))),
        Err(LocalIpcError::UnauthorizedPeer(_))
    ));
    assert!(matches!(
        validator.validate(&PeerCredentials::new(Some(1000), Some(43))),
        Err(LocalIpcError::UnauthorizedPeer(_))
    ));
    assert_eq!(
        validator
            .validate(&PeerCredentials::new(None, Some(42)))
            .unwrap_err(),
        LocalIpcError::UnauthenticatedPeer
    );
    assert_eq!(
        PeerValidator::new(None, None, false, false)
            .validate(&PeerCredentials::new(Some(7), Some(9)))
            .unwrap_err(),
        LocalIpcError::UnauthenticatedPeer
    );
}

#[test]
fn endpoint_for_state_dir_includes_role_and_listener_round_trips() {
    let base = std::env::temp_dir().join(format!("quantlinks-ipc-state-{}", std::process::id()));
    let default_endpoint = LocalEndpoint::for_state_dir(&base, "field-relay");
    assert!(default_endpoint.name().contains("field-relay"));
    #[cfg(unix)]
    assert!(default_endpoint.name().contains("netd-field-relay.sock"));

    let (roundtrip_endpoint, cleanup_dir) = test_endpoint("roundtrip");
    let listener = LocalListener::bind(roundtrip_endpoint).unwrap();
    let server_endpoint = listener.endpoint().clone();
    let handle = std::thread::spawn(move || {
        let mut connection = listener.accept().unwrap();
        let credentials = connection.peer_credentials().unwrap();
        let validator = PeerValidator::current_user().unwrap();
        validator.validate(&credentials).unwrap();
        let message: String = connection.read_json_line().unwrap();
        assert_eq!(message, "hello");
        connection.write_json_line(&"world").unwrap();
        credentials
    });
    let mut client = LocalConnection::connect(&server_endpoint).unwrap();
    client.write_json_line(&"hello").unwrap();
    let reply: String = client.read_json_line().unwrap();
    assert_eq!(reply, "world");
    let server_creds = handle.join().unwrap();
    assert!(server_creds.uid.is_some() || server_creds.pid.is_some());
    drop(client);
    if let Some(dir) = cleanup_dir {
        match std::fs::remove_dir_all(dir) {
            Ok(()) => {}
            Err(_error) => {}
        }
    }
}

#[cfg(unix)]
#[test]
fn listener_recovers_stale_socket_path_and_rejects_live_listener() {
    let (endpoint, cleanup_dir) = test_endpoint("stale");
    let path = endpoint.name().to_string();
    {
        let stale = std::os::unix::net::UnixListener::bind(&path).unwrap();
        drop(stale);
    }
    assert!(std::path::Path::new(&path).exists());
    let live = LocalListener::bind(endpoint.clone()).unwrap();
    assert!(matches!(
        LocalListener::bind(endpoint),
        Err(LocalIpcError::Io(_))
    ));
    drop(live);
    if let Some(dir) = cleanup_dir {
        match std::fs::remove_dir_all(dir) {
            Ok(()) => {}
            Err(_error) => {}
        }
    }
}

#[test]
fn listener_accepts_sequential_connections_on_one_instance() {
    let (endpoint, cleanup_dir) = test_endpoint("sequential");
    let listener = LocalListener::bind(endpoint).unwrap();
    let server_endpoint = listener.endpoint().clone();
    let handle = std::thread::spawn(move || {
        for expected in ["one", "two"] {
            let mut connection = listener.accept().unwrap();
            let message: String = connection.read_json_line().unwrap();
            assert_eq!(message, expected);
            connection.write_json_line(&expected).unwrap();
        }
    });
    for expected in ["one", "two"] {
        let mut client = LocalConnection::connect(&server_endpoint).unwrap();
        client.write_json_line(&expected).unwrap();
        let reply: String = client.read_json_line().unwrap();
        assert_eq!(reply, expected);
    }
    handle.join().unwrap();
    if let Some(dir) = cleanup_dir {
        match std::fs::remove_dir_all(dir) {
            Ok(()) => {}
            Err(_error) => {}
        }
    }
}

#[cfg(unix)]
#[test]
fn unix_listener_socket_is_owner_only() {
    use std::os::unix::fs::PermissionsExt;
    let (endpoint, cleanup_dir) = test_endpoint("mode");
    let path = endpoint.name().to_string();
    let listener = LocalListener::bind(endpoint).unwrap();
    let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
    drop(listener);
    assert!(!std::path::Path::new(&path).exists());
    if let Some(dir) = cleanup_dir {
        match std::fs::remove_dir_all(dir) {
            Ok(()) => {}
            Err(_error) => {}
        }
    }
}

#[cfg(unix)]
#[test]
fn binding_leaves_concurrent_permissions_alone() {
    use std::os::unix::fs::PermissionsExt;
    let (endpoint, cleanup_dir) = test_endpoint("umask");
    let dir = std::path::Path::new(endpoint.name())
        .parent()
        .unwrap()
        .to_path_buf();
    let mode_of = |index: usize| {
        let probe = dir.join(format!("probe-{index}"));
        std::fs::create_dir(&probe).unwrap();
        std::fs::metadata(&probe).unwrap().permissions().mode()
    };
    let expected = mode_of(usize::MAX);
    let binder = std::thread::spawn(move || {
        for _ in 0..500 {
            drop(LocalListener::bind(endpoint.clone()).unwrap());
        }
    });
    for index in 0..500 {
        assert_eq!(mode_of(index), expected);
    }
    binder.join().unwrap();
    // A path that fills the whole address field still binds.
    let longest = if cfg!(any(target_os = "linux", target_os = "android")) {
        108
    } else {
        104
    };
    let remaining = longest - dir.join("").as_os_str().len();
    let longest_endpoint =
        LocalEndpoint::new(dir.join("s".repeat(remaining)).display().to_string());
    let listener = LocalListener::bind(longest_endpoint.clone()).unwrap();
    LocalConnection::connect(&longest_endpoint).unwrap();
    drop(listener);
    if let Some(cleanup) = cleanup_dir {
        std::fs::remove_dir_all(cleanup).unwrap();
    }
}

#[cfg(unix)]
#[test]
fn accepted_connection_times_out_when_client_sends_nothing() {
    let (endpoint, cleanup_dir) = test_endpoint("timeout");
    let listener = LocalListener::bind(endpoint).unwrap();
    let server_endpoint = listener.endpoint().clone();
    let handle = std::thread::spawn(move || {
        let mut connection = listener.accept().unwrap();
        connection.read_json_line::<String>().is_err()
    });
    let _client = LocalConnection::connect(&server_endpoint).unwrap();
    assert!(handle.join().unwrap());
    if let Some(dir) = cleanup_dir {
        match std::fs::remove_dir_all(dir) {
            Ok(()) => {}
            Err(_error) => {}
        }
    }
}
