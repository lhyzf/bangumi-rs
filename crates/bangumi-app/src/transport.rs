//! HTTP transport port. The core builds requests; this module executes them.
//!
//! `UreqTransport` is the native implementation (blocking, executed on
//! background threads). A `DemoTransport` in `demo.rs` serves canned
//! responses for screenshots and tests.

use bangumi_core::api::{Method, Request};
use std::fmt;

/// HTTP User-Agent identifying this client to the Bangumi API.
///
/// The API requires non-browser clients to name their developer and
/// application; open-source projects also attach the project homepage, and
/// distributed builds include the version:
/// `<developer-id>/<app-name>/<version> (<project-url>)`.
/// See <https://github.com/bangumi/api/blob/master/docs-raw/user%20agent.md>.
pub const USER_AGENT: &str = concat!(
    "lhyzf/bangumi-rs/",
    env!("CARGO_PKG_VERSION"),
    " (https://github.com/lhyzf/bangumi-rs)"
);

#[derive(Debug, Clone)]
pub enum TransportError {
    Network(String),
    /// Non-2xx response: status code and body.
    Status(i64, String),
}

impl fmt::Display for TransportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Network(e) => write!(f, "{e}"),
            Self::Status(code, _) => write!(f, "HTTP {code}"),
        }
    }
}

impl std::error::Error for TransportError {}

/// The transport port: one method, one request, one response body.
pub trait Transport: Send + Sync {
    /// Test transports can exchange synthetic grants without a developer account.
    fn oauth_available(&self) -> bool {
        true
    }

    fn send(&self, req: &Request, bearer: Option<&str>) -> Result<String, TransportError>;
}

/// Native transport built on `ureq`, honoring `http_proxy`/`https_proxy`.
pub struct UreqTransport {
    agent: ureq::Agent,
}

impl UreqTransport {
    /// `mode`: "none" (direct), "system" (environment/system proxy),
    /// "custom" (use `custom` as the proxy URL).
    pub fn with_proxy(mode: &str, custom: &str) -> Self {
        let proxy = resolve_proxy(mode, custom);
        let mut builder = ureq::AgentBuilder::new()
            .timeout_connect(std::time::Duration::from_secs(15))
            .timeout_read(std::time::Duration::from_secs(30));
        if let Some(proxy) = proxy
            && let Ok(p) = ureq::Proxy::new(proxy)
        {
            builder = builder.proxy(p);
        }
        Self {
            agent: builder.build(),
        }
    }

    pub fn new() -> Self {
        Self::with_proxy("system", "")
    }
}

/// The proxy URL the transport resolves for these settings, shared with the
/// UI layer so GPUI asset loads (remote covers) route the same way.
pub fn resolve_proxy(mode: &str, custom: &str) -> Option<String> {
    match mode {
        "none" => None,
        "custom" if !custom.trim().is_empty() => Some(custom.trim().to_string()),
        _ => system_proxy(),
    }
}

impl Default for UreqTransport {
    fn default() -> Self {
        Self::new()
    }
}

fn system_proxy() -> Option<String> {
    for key in ["https_proxy", "HTTPS_PROXY", "http_proxy", "HTTP_PROXY"] {
        if let Ok(v) = std::env::var(key)
            && !v.is_empty()
        {
            return Some(v);
        }
    }
    platform_system_proxy()
}

/// Read system proxy settings from WinINET or SystemConfiguration after checking
/// environment overrides.
#[cfg(target_os = "macos")]
fn platform_system_proxy() -> Option<String> {
    use system_configuration::core_foundation::base::TCFType;
    use system_configuration::core_foundation::boolean::CFBoolean;
    use system_configuration::core_foundation::number::CFNumber;
    use system_configuration::core_foundation::string::CFString;
    use system_configuration::dynamic_store::SCDynamicStoreBuilder;

    let store = SCDynamicStoreBuilder::new("bangumi-rs-proxy").build();
    let proxies = store.get_proxies()?;
    let get_str = |key: &str| -> Option<String> {
        proxies
            .find(CFString::new(key))
            .and_then(|v| v.clone().downcast::<CFString>())
            .map(|s| s.to_string())
    };
    // macOS reports the *Enable keys as CFBoolean or CFNumber depending on
    // how the proxy was configured, so accept either representation.
    let get_flag = |key: &str| -> bool {
        let Some(value) = proxies.find(CFString::new(key)) else {
            return false;
        };
        if let Some(b) = value.clone().downcast::<CFBoolean>() {
            return b.as_concrete_TypeRef() == CFBoolean::true_value().as_concrete_TypeRef();
        }
        if let Some(n) = value.clone().downcast::<CFNumber>() {
            return n.to_i64().map(|n| n != 0).unwrap_or(false);
        }
        false
    };
    let get_port = |key: &str| -> Option<u16> {
        proxies
            .find(CFString::new(key))
            .and_then(|v| v.clone().downcast::<CFNumber>())
            .and_then(|n| n.to_i64())
            .map(|n| n as u16)
    };
    for (enable, host, port) in [
        ("HTTPSEnable", "HTTPSProxy", "HTTPSPort"),
        ("HTTPEnable", "HTTPProxy", "HTTPPort"),
    ] {
        if get_flag(enable)
            && let (Some(host), Some(port)) = (get_str(host), get_port(port))
        {
            return Some(format!("http://{host}:{port}"));
        }
    }
    None
}

/// The WinINET proxy of the current user (`ProxyEnable`/`ProxyServer`).
#[cfg(target_os = "windows")]
fn platform_system_proxy() -> Option<String> {
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let internet = hkcu
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Internet Settings")
        .ok()?;
    let enabled: u32 = internet.get_value("ProxyEnable").unwrap_or(0);
    if enabled == 0 {
        return None;
    }
    let server: String = internet.get_value("ProxyServer").ok()?;
    if server.contains('=') {
        // Per-protocol list: "http=host:port;https=host:port;socks=…".
        for part in server.split(';') {
            if let Some((scheme, addr)) = part.split_once('=')
                && (scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http"))
            {
                return Some(format!("http://{addr}"));
            }
        }
        None
    } else if server.trim().is_empty() {
        None
    } else {
        Some(format!("http://{server}"))
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn platform_system_proxy() -> Option<String> {
    None
}

impl Transport for UreqTransport {
    fn oauth_available(&self) -> bool {
        bangumi_core::oauth_configured()
    }

    fn send(&self, req: &Request, bearer: Option<&str>) -> Result<String, TransportError> {
        let mut builder = match req.method {
            Method::Get => self.agent.get(&req.url),
            Method::Post => self.agent.post(&req.url),
        };
        builder = builder
            .set("User-Agent", USER_AGENT)
            .set("Cookie", "chii_searchDateLine=0");
        if let Some(token) = bearer {
            builder = builder.set("Authorization", &format!("Bearer {token}"));
        }
        #[cfg(debug_assertions)]
        let mut trace = crate::network_debug::Trace::api(&builder, req);
        let result = match &req.form {
            Some(form) => {
                let pairs: Vec<(&str, &str)> =
                    form.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
                builder.send_form(&pairs)
            }
            None => builder.call(),
        };
        #[cfg(debug_assertions)]
        trace.response(&result);
        #[cfg(debug_assertions)]
        let mut read = |resp| trace.read_api(resp);
        #[cfg(not(debug_assertions))]
        let read = ureq::Response::into_string;
        match result {
            Ok(resp) => read(resp).map_err(|e| TransportError::Network(e.kind().to_string())),
            Err(ureq::Error::Status(code, resp)) => {
                let body = read(resp).unwrap_or_default();
                Err(TransportError::Status(code as i64, body))
            }
            Err(ureq::Error::Transport(e)) => {
                Err(TransportError::Network(format!("{:?}", e.kind())))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_native_transport() {
        let _t = UreqTransport::new();
    }
}
