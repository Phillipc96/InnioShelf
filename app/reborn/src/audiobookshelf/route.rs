//! Route an explicit home network to a local HTTPS listener. Keep the public
//! origin for TLS verification (SNI), Host, cookies, and the offline account.
//! Even a different access point with the same SSID cannot relax TLS checks.
use super::{safe_base, Result};
use reborn_ui::WifiStatus;
use std::{
    io::{Read, Write},
    process::{Command, Stdio},
    sync::Mutex,
    time::{Duration, Instant},
};

#[derive(Clone, Debug, PartialEq)]
struct Home {
    origin: String,
    connect: String,
}

#[derive(Default)]
struct State {
    home: Option<Home>,
    retry_at: Option<Instant>,
}

static STATE: Mutex<State> = Mutex::new(State {
    home: None,
    retry_at: None,
});

fn endpoint(url: &str) -> Option<(&str, u16, &str)> {
    if !safe_base(url) {
        return None;
    }
    let rest = url.strip_prefix("https://")?;
    let (address, path) = rest.split_once('/').unwrap_or((rest, ""));
    let (host, port) = if address.ends_with(']') || !address.contains(':') {
        (address, 443)
    } else {
        let (h, p) = address.rsplit_once(':')?;
        (h, p.parse::<u16>().ok()?)
    };
    if port == 0 || host.is_empty() || host.len() > 253 {
        return None;
    }
    if let Some(ip) = host.strip_prefix('[').and_then(|h| h.strip_suffix(']')) {
        ip.parse::<std::net::Ipv6Addr>().ok()?;
    } else if !host
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.'))
    {
        return None;
    }
    Some((host, port, path.trim_end_matches('/')))
}

pub(super) fn valid_home(url: &str) -> bool {
    endpoint(url).is_some()
}

fn home_for(account: &str, wifi: &WifiStatus, ssid: &str, home_url: &str) -> Option<Home> {
    let trusted = matches!(wifi, WifiStatus::Connected(n) | WifiStatus::NoInternet(n) if n == ssid);
    if ssid.is_empty() || !valid_home(home_url) || !trusted {
        return None;
    }
    let (origin, _) = account.split_once('\n')?;
    let (host, port, path) = endpoint(origin)?;
    let (local, local_port, local_path) = endpoint(home_url)?;
    if (!local_path.is_empty() && local_path != path) || (host == local && port == local_port) {
        return None;
    }
    Some(Home {
        origin: origin.to_owned(),
        connect: format!("{host}:{port}:{local}:{local_port}"),
    })
}

pub(super) fn update(account: &str, wifi: &WifiStatus, ssid: &str, home_url: &str) -> bool {
    let Ok(mut state) = STATE.lock() else {
        return false;
    };
    let home = home_for(account, wifi, ssid, home_url);
    if state.home == home {
        return false;
    }
    *state = State {
        home,
        retry_at: None,
    };
    true
}

pub(super) fn command(base: &str) -> (Command, bool) {
    let mut command = reborn_platform::innio_https();
    command.args(["--globoff", "--noproxy", "*"]);
    if let Ok(state) = STATE.lock() {
        if let Some(home) = &state.home {
            if home.origin == base && state.retry_at.is_none_or(|at| at <= Instant::now()) {
                command.args(["--connect-to", &home.connect, "--connect-timeout", "2"]);
                return (command, true);
            }
        }
    }
    (command, false)
}

// A failed home connection falls back to the usual address immediately.
// Avoid waiting through another local timeout on every streamed range.
pub(super) fn failed(base: &str) {
    if let Ok(mut state) = STATE.lock() {
        if state.home.as_ref().is_some_and(|h| h.origin == base) {
            state.retry_at = Some(Instant::now() + Duration::from_secs(90));
        }
    }
}

pub(super) fn capture(
    base: &str,
    replay_safe: bool,
    input: &[u8],
    limit: u64,
    prepare: impl Fn(&mut Command),
) -> Result<Vec<u8>> {
    for attempt in 0..2 {
        let (mut command, home) = command(base);
        prepare(&mut command);
        let mut child = command
            .args(["--write-out", "\n%{response_code} %{size_request}"])
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|_| "Network unavailable")?;
        let sent = child
            .stdin
            .take()
            .is_some_and(|mut s| s.write_all(input).is_ok());
        let mut data = Vec::new();
        let read = child
            .stdout
            .take()
            .is_some_and(|s| s.take(limit + 32).read_to_end(&mut data).is_ok());
        let status = child.wait().map_err(|_| "Connection failed")?;
        if status.success() && sent && read {
            // Require an actual successful HTTP response. Never follow redirects
            // or treat a login portal as a successful API update.
            let n = data
                .iter()
                .rposition(|b| *b == b'\n')
                .ok_or("Unexpected server reply")?;
            if n as u64 > limit || data.get(n + 1) != Some(&b'2') {
                return Err("Unexpected server reply");
            }
            data.truncate(n);
            return Ok(data);
        }
        let code = status.code();
        if code == Some(22) {
            return Err("Check server and login");
        }
        // Only retry writes when the failure happened before the HTTP request.
        if attempt == 0 && home {
            failed(base);
            // A stalled TCP/TLS handshake may also surface as a timeout.
            // No response code, no body, and no HTTP bytes sent are required
            // before retrying a token rotation or a progress update.
            let before_send = code == Some(28) && data == b"\n000 0";
            if replay_safe || before_send || matches!(code, Some(5 | 6 | 7 | 35 | 51 | 60)) {
                continue;
            }
        }
        break;
    }
    Err("Check Wi-Fi and URL")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_saved_wifi_routes_and_the_original_https_origin_is_kept() {
        let account = "https://books.example:9443/abs\nreader";
        let home = "https://192.168.1.17";
        let wifi = WifiStatus::NoInternet("Home".into());
        let local = home_for(account, &wifi, "Home", home).unwrap();
        assert_eq!(local.origin, "https://books.example:9443/abs");
        assert_eq!(local.connect, "books.example:9443:192.168.1.17:443");
        assert!(home_for(account, &wifi, "Guest", home).is_none());
        assert!(home_for(account, &WifiStatus::Disconnected, "Home", home).is_none());
        assert!(home_for(account, &wifi, "Home", "https://home.local/other").is_none());
        assert!(home_for("", &wifi, "Home", home).is_none());
    }

    #[test]
    fn reject_bad_or_insecure_destinations() {
        assert!(valid_home("https://home.local:8081"));
        assert!(valid_home("https://[fd00::1]:8443"));
        for bad in [
            "http://home",
            "https://user@home",
            "https://home:65536",
            "https://x:443:evil:443",
            "https://:443",
            "https://home\n",
        ] {
            assert!(!valid_home(bad));
        }
    }
}
