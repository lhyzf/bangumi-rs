//! HTTP freshness for the private image cache (RFC 9111 sections 4.2 and 5).

use chrono::{DateTime, NaiveDateTime};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CachePolicy {
    Default,
    Until(SystemTime),
    Skip,
}

impl CachePolicy {
    /// Capture the deadline before reading the body. Neither a slow download
    /// nor a slow decode should extend the server's freshness lifetime.
    pub fn from_response(response: &ureq::Response, received: SystemTime, delay: Duration) -> Self {
        let mut max_age = None;
        for field in response.all("Cache-Control") {
            for part in field.split(',') {
                let (name, value) = part.split_once('=').unwrap_or((part, ""));
                match name.trim().to_ascii_lowercase().as_str() {
                    // There are no validators on disk. Re-fetch instead of reusing
                    // a response that needs validation, even when it has a max-age.
                    "no-store" | "no-cache" => return Self::Skip,
                    "max-age" => {
                        let value = value.trim();
                        let value = value
                            .strip_prefix('"')
                            .and_then(|s| s.strip_suffix('"'))
                            .unwrap_or(value);
                        let Some(seconds) = seconds(value) else {
                            return Self::Skip;
                        };
                        if max_age.replace(seconds).is_some() {
                            return Self::Skip;
                        }
                    }
                    _ => {}
                }
            }
        }

        let date = response
            .header("Date")
            .and_then(http_date)
            .unwrap_or(received);
        let lifetime = if let Some(age) = max_age {
            age
        } else if let Some(expires) = response.header("Expires") {
            let Some(end) = http_date(expires) else {
                return Self::Skip;
            };
            end.duration_since(date).unwrap_or_default()
        } else {
            return Self::Default;
        };
        let age = match response.header("Age") {
            Some(value) => seconds(value.trim()).unwrap_or(Duration::MAX),
            None => Duration::ZERO,
        };
        let apparent = received.duration_since(date).unwrap_or_default();
        let remaining = lifetime.saturating_sub(apparent.max(age.saturating_add(delay)));
        if remaining.is_zero() {
            return Self::Skip;
        }
        received
            .checked_add(remaining)
            .map_or(Self::Skip, Self::Until)
    }
}

fn seconds(value: &str) -> Option<Duration> {
    if !value.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    value.parse().ok().map(Duration::from_secs)
}

fn http_date(value: &str) -> Option<SystemTime> {
    let value = value.trim();
    let date = DateTime::parse_from_rfc2822(value)
        .ok()
        .map(|date| date.naive_utc())
        .or_else(|| {
            // HTTP recipients can also encounter RFC 850 and asctime dates.
            ["%A, %d-%b-%y %T GMT", "%a %b %e %T %Y"]
                .iter()
                .find_map(|format| NaiveDateTime::parse_from_str(value, format).ok())
        })?;
    // Converting an arbitrary server date directly to SystemTime can panic
    // before the Windows epoch. Pre-Unix dates cannot be future deadlines.
    let seconds = u64::try_from(date.and_utc().timestamp()).ok()?;
    UNIX_EPOCH.checked_add(Duration::from_secs(seconds))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy(headers: &str) -> CachePolicy {
        let response = format!("HTTP/1.1 200 OK\r\n{headers}\r\n\r\n")
            .parse()
            .unwrap();
        CachePolicy::from_response(&response, received(), Duration::from_secs(2))
    }

    fn received() -> SystemTime {
        http_date("Sun, 06 Nov 1994 08:49:37 GMT").unwrap()
    }

    #[test]
    fn private_max_age_overrides_expires_and_accounts_for_intermediaries() {
        let headers = "Cache-Control: private, s-maxage=1\r\nCache-Control: MAX-AGE = \"120\"\r\nAge: 18\r\nExpires: 0";
        assert_eq!(
            policy(headers),
            CachePolicy::Until(received() + Duration::from_secs(100))
        );
        let headers =
            "Cache-Control: max-age=120\r\nDate: Sun, 06 Nov 1994 08:48:37 GMT\r\nAge: 20";
        assert_eq!(
            policy(headers),
            CachePolicy::Until(received() + Duration::from_secs(60))
        );
    }

    #[test]
    fn expires_uses_date_or_receipt_and_absent_lifetime_uses_default() {
        assert_eq!(
            policy("Cache-Control: public, immutable"),
            CachePolicy::Default
        );
        assert_eq!(
            policy("Expires: Sun Nov  6 08:50:37 1994"),
            CachePolicy::Until(received() + Duration::from_secs(58))
        );
        let headers =
            "Date: Sun, 06 Nov 1994 08:49:40 GMT\r\nExpires: Sunday, 06-Nov-94 08:50:40 GMT";
        assert_eq!(
            policy(headers),
            CachePolicy::Until(received() + Duration::from_secs(58))
        );
    }

    #[test]
    fn bypasses_prohibited_stale_or_ambiguous_responses() {
        for headers in [
            "Cache-Control: public, max-age=180\r\nCache-Control: NO-STORE",
            "Cache-Control: no-cache, max-age=60",
            "Cache-Control: max-age=0",
            "Cache-Control: max-age=20\r\nAge: 18",
            "Cache-Control: max-age=20, max-age=30",
            "Cache-Control: max-age=invalid",
            "Cache-Control: max-age=18446744073709551616",
            "Expires: 0",
            "Expires: 01 Jan 1500 00:00:00 GMT",
            "Expires: Sun, 06 Nov 1994 08:49:36 GMT",
        ] {
            assert_eq!(policy(headers), CachePolicy::Skip, "{headers}");
        }
    }
}
