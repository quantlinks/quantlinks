//! Loopback web-mode hardening: disabled by default, per-launch bearer token,
//! strict Host/Origin checks, DNS-rebinding protection, and no cookie sessions.

use alloc::string::String;
use core::fmt;
use core::net::Ipv4Addr;

use crate::error::DaemonError;
use crate::local_auth::SessionToken;

/// Web request metadata checked before dispatch.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebRequest {
    /// HTTP method.
    pub method: String,
    /// `Host` header.
    pub host: Option<String>,
    /// `Origin` header.
    pub origin: Option<String>,
    /// `Cookie` header, if any (always rejected).
    pub cookie: Option<String>,
    /// `Authorization` header.
    pub authorization: Option<String>,
}

impl WebRequest {
    /// Builds a request for hardening tests or an HTTP adapter.
    #[must_use]
    pub fn new(
        method: &str,
        host: Option<&str>,
        origin: Option<&str>,
        cookie: Option<&str>,
        authorization: Option<&str>,
    ) -> Self {
        Self {
            method: String::from(method),
            host: host.map(String::from),
            origin: origin.map(String::from),
            cookie: cookie.map(String::from),
            authorization: authorization.map(String::from),
        }
    }
}

/// Loopback web administration policy.
pub struct WebPolicy {
    /// Whether `netd --web` was explicitly enabled.
    enabled: bool,
    /// Loopback bind address.
    bind: Ipv4Addr,
    /// Loopback bind port.
    port: u16,
    /// Per-launch bearer token.
    token: SessionToken,
}

impl fmt::Debug for WebPolicy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WebPolicy")
            .field("enabled", &self.enabled)
            .field("bind", &self.bind)
            .field("port", &self.port)
            .field("token", &self.token)
            .finish()
    }
}

impl WebPolicy {
    /// Returns the default disabled policy (loopback HTTP is off by default).
    #[must_use]
    pub const fn disabled(token: SessionToken) -> Self {
        Self {
            enabled: false,
            bind: Ipv4Addr::LOCALHOST,
            port: 0,
            token,
        }
    }

    /// Enables loopback web mode on `127.0.0.1:<port>`.
    ///
    /// # Errors
    ///
    /// Returns [`DaemonError::WebHardening`] for port zero.
    pub fn for_loopback(port: u16, token: SessionToken) -> Result<Self, DaemonError> {
        if port == 0 {
            return Err(DaemonError::WebHardening(String::from(
                "web mode requires a non-zero loopback port",
            )));
        }
        Ok(Self {
            enabled: true,
            bind: Ipv4Addr::LOCALHOST,
            port,
            token,
        })
    }

    /// Creates a policy from an explicit bind address, rejecting non-loopback
    /// binds.
    ///
    /// # Errors
    ///
    /// Returns [`DaemonError::WebHardening`] for non-loopback addresses or
    /// port zero.
    pub fn bind(bind: Ipv4Addr, port: u16, token: SessionToken) -> Result<Self, DaemonError> {
        if !bind.is_loopback() {
            return Err(DaemonError::WebHardening(alloc::format!(
                "web mode must bind to loopback, not {bind}"
            )));
        }
        if port == 0 {
            return Err(DaemonError::WebHardening(String::from(
                "web mode requires a non-zero port",
            )));
        }
        Ok(Self {
            enabled: true,
            bind,
            port,
            token,
        })
    }

    /// Returns whether web mode is enabled.
    #[must_use]
    pub const fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Returns the bind address.
    #[must_use]
    pub const fn bind_addr(&self) -> Ipv4Addr {
        self.bind
    }

    /// Returns the bind port.
    #[must_use]
    pub const fn port(&self) -> u16 {
        self.port
    }

    /// Returns the single allowed Origin/Host authority.
    #[must_use]
    pub fn expected_host(&self) -> String {
        alloc::format!("{}:{}", self.bind, self.port)
    }

    /// Returns the single allowed browser Origin.
    #[must_use]
    pub fn expected_origin(&self) -> String {
        alloc::format!("http://{}:{}", self.bind, self.port)
    }

    /// Authorizes a loopback web request.
    ///
    /// # Errors
    ///
    /// Returns [`DaemonError::WebDisabled`] when web mode is off, or
    /// [`DaemonError::WebHardening`] for Host, Origin, cookie, or token
    /// violations.
    pub fn authorize(&self, request: &WebRequest) -> Result<(), DaemonError> {
        if !self.enabled {
            return Err(DaemonError::WebDisabled);
        }
        if request.cookie.is_some() {
            return Err(DaemonError::WebHardening(String::from(
                "cookie-based sessions are not accepted",
            )));
        }
        let expected_host = self.expected_host();
        let host_matches = request
            .host
            .as_deref()
            .is_some_and(|host| host.eq_ignore_ascii_case(&expected_host));
        if !host_matches {
            return Err(DaemonError::WebHardening(String::from(
                "Host header must match the loopback authority (DNS rebinding blocked)",
            )));
        }
        let expected_origin = self.expected_origin();
        match request.origin.as_deref() {
            Some(origin) if origin == expected_origin => {}
            Some(_origin) => {
                return Err(DaemonError::WebHardening(String::from(
                    "Origin header does not match the loopback origin (CSRF blocked)",
                )));
            }
            None => {
                let safe_method = request.method.eq_ignore_ascii_case("GET")
                    || request.method.eq_ignore_ascii_case("HEAD");
                if !safe_method {
                    return Err(DaemonError::WebHardening(String::from(
                        "state-changing requests require a matching Origin header",
                    )));
                }
            }
        }
        let Some(authorization) = request.authorization.as_deref() else {
            return Err(DaemonError::WebHardening(String::from(
                "missing per-launch bearer token",
            )));
        };
        let Some(token) = authorization.strip_prefix("Bearer ") else {
            return Err(DaemonError::WebHardening(String::from(
                "authorization must use the Bearer scheme",
            )));
        };
        self.token.validate(token).map_err(|_error| {
            DaemonError::WebHardening(String::from("invalid launch bearer token"))
        })
    }
}
