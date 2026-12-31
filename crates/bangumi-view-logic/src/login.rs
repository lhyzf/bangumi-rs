//! The web-login round trip: the authorization URL handed to the
//! browser, the redirect the web page calls back with, and the small state
//! machine carrying one attempt from "browser opened" to a code in hand.
//!
//! Pure and renderer-independent: the UI reduces actions into [`LoginFlow`],
//! while `bangumi-app` owns the browser, the scheme registration and the
//! callback plumbing. The authorization `code` inside a redirect is a
//! credential — nothing in this module may surface it in logs or `Debug`
//! output (the derive is written by hand to redact it).

use bangumi_core::api::oauth;
use bangumi_core::{CLIENT_ID, REDIRECT_URL};

/// How long one browser round trip stays "waiting" before the interface
/// offers a retry. The authorization itself may legitimately take longer (the
/// user may still be signing in at bgm.tv); a redirect arriving after the
/// deadline still completes the login — only the hint changes.
pub const WAIT_TIMEOUT_SECS: i64 = 5 * 60;

/// The authorization request and code exchange must use the exact callback registered at
/// <https://bgm.tv/dev/app>.
pub fn redirect_url() -> &'static str {
    REDIRECT_URL
}

/// The authorization page for one attempt (`How-to-Auth.md` §1): the app's
/// client id plus the per-attempt `state` nonce the provider echoes back.
pub fn authorize_url(state: &str) -> String {
    oauth::authorize_url(CLIENT_ID, state)
}

/// Whether `url` is addressed to this client's redirect (`bangumi-rs://authorize`),
/// whatever its query says. Used to spot a callback among launch arguments.
pub fn is_redirect_url(url: &str) -> bool {
    base_of(url).is_some()
}

/// The base (`scheme://host/path`) before the query, when it matches the
/// registered redirect. Comparison ignores case and tolerates the trailing
/// slash a redirect may carry.
fn base_of(url: &str) -> Option<&str> {
    let (base, _) = url.split_once('?').unwrap_or((url, ""));
    let base = base.strip_suffix('/').unwrap_or(base);
    let registered = REDIRECT_URL.strip_suffix('/').unwrap_or(REDIRECT_URL);
    base.eq_ignore_ascii_case(registered).then_some(base)
}

/// The authorization response carried at the redirect URL. `NotOurs` means
/// the URL is addressed to some other handler and is none of our business.
/// (`Debug` is written by hand below — the derived one would print the code.)
#[derive(Clone, PartialEq, Eq)]
pub enum Redirect {
    /// A fresh authorization code, with the `state` echo when the provider
    /// sent one (it is documented as optional output, so its absence is not
    /// an error).
    Code { code: String, state: Option<String> },
    /// The user refused, or the provider declined for its own reasons
    /// (`error=access_denied` and friends).
    Denied { error: String },
    /// Addressed to the redirect but without a usable `code` or `error`.
    Malformed,
    /// Not this client's redirect URL.
    NotOurs,
}

// The `code` is a credential: never let a derived `Debug` print it.
impl std::fmt::Debug for Redirect {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Code { state, .. } => f
                .debug_struct("Code")
                .field("code", &"<redacted>")
                .field("state", state)
                .finish(),
            Self::Denied { error } => f.debug_struct("Denied").field("error", error).finish(),
            Self::Malformed => f.write_str("Malformed"),
            Self::NotOurs => f.write_str("NotOurs"),
        }
    }
}

/// Parse the authorization response at a redirect URL (`How-to-Auth.md` §2:
/// `bangumi-rs://authorize?code=CODE`). Query values are percent-decoded; the
/// `+` form is left alone — the provider's values never carry it.
pub fn parse_redirect(url: &str) -> Redirect {
    if base_of(url).is_none() {
        return Redirect::NotOurs;
    }
    let Some((_, query)) = url.split_once('?') else {
        return Redirect::Malformed;
    };
    let mut code = None;
    let mut state = None;
    let mut error = None;
    for pair in query.split('&').filter(|p| !p.is_empty()) {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        let value = percent_decode(value);
        match key {
            "code" => code = Some(value),
            "state" => state = Some(value),
            "error" => error = Some(value),
            // `error_description` and friends carry provider prose: ignored
            // on purpose (never shown or logged).
            _ => {}
        }
    }
    match (error, code) {
        (Some(error), _) => Redirect::Denied { error },
        (None, Some(code)) if !code.is_empty() => Redirect::Code { code, state },
        _ => Redirect::Malformed,
    }
}

/// Decode `%XX` escapes; invalid sequences are kept literally so a mangled
/// value can never silently become another one.
fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(byte) = u8::from_str_radix(&input[i + 1..i + 3], 16)
        {
            out.push(byte);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| input.to_string())
}

/// Where one login attempt stands. The dialog behind the login screen and
/// the login page read this to show the wait, the exchange, or a retry.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Phase {
    /// No attempt: the login screen is idle.
    #[default]
    Idle,
    /// The browser was sent to the authorization page; the callback has not
    /// arrived yet.
    Waiting,
    /// A code arrived and the token exchange is in flight.
    Exchanging,
    /// The attempt ended short of a token; the failure says what to tell the
    /// user, and a retry starts a fresh attempt.
    Failed(Failure),
}

/// Why an attempt failed. The wording lives in the catalogs
/// (`dialogs.login.*`), never here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// The authorization page reported a refusal.
    Denied,
    /// The callback carried nothing usable, or its `state` did not match the
    /// attempt in flight (the CSRF check of `How-to-Auth.md` §1).
    Invalid,
    /// No callback arrived within [`WAIT_TIMEOUT_SECS`].
    Timeout,
    /// The code arrived but the token exchange failed.
    Exchange,
}

/// What the UI must do with a redirect that arrived.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RedirectOutcome {
    /// Exchange this code for a token.
    Exchange(String),
    /// The attempt failed for this reason.
    Refused(Failure),
    /// Not our redirect URL; ignore it.
    NotForUs,
}

/// The state of one web-login attempt, in seconds on the wall clock
/// (`bangumi_app::service::now_seconds`) so tests can drive it.
#[derive(Debug, Clone, Default)]
pub struct LoginFlow {
    phase: Phase,
    /// The `state` nonce of the attempt in flight (the CSRF check).
    state: Option<String>,
    /// When the wait times out.
    deadline: Option<i64>,
}

impl LoginFlow {
    pub fn phase(&self) -> &Phase {
        &self.phase
    }

    /// Whether an attempt is on screen (waiting, exchanging or failed).
    pub fn is_active(&self) -> bool {
        !matches!(self.phase, Phase::Idle)
    }

    /// Begin an attempt: remember the CSRF nonce and return the authorization
    /// URL the browser should open.
    pub fn begin(&mut self, state: String, now: i64) -> String {
        self.phase = Phase::Waiting;
        self.state = Some(state.clone());
        self.deadline = Some(now + WAIT_TIMEOUT_SECS);
        authorize_url(&state)
    }

    /// Fold an incoming redirect into the attempt. A code is handed back for
    /// the exchange only when it belongs to an attempt this process knows
    /// about: its `state` echo must match the nonce of that attempt, or be
    /// absent for a provider that never echoes it. A code with no attempt in
    /// flight (or a nonce no attempt asked for) is refused — on Windows the
    /// redirect is delivered to a fresh process, and skipping the check
    /// there is what made the protection ineffective. The caller restores
    /// the persisted nonce with [`Self::resume`] before folding a redirect
    /// that arrives in another process.
    pub fn on_redirect(&mut self, url: &str) -> RedirectOutcome {
        match parse_redirect(url) {
            Redirect::NotOurs => RedirectOutcome::NotForUs,
            Redirect::Code { code, state } => {
                let Some(expected) = self.state.as_deref() else {
                    // Reject unsolicited callbacks before attempting a token exchange.
                    self.phase = Phase::Failed(Failure::Invalid);
                    self.clear();
                    return RedirectOutcome::Refused(Failure::Invalid);
                };
                // Validate an echoed state against the pending attempt. The provider can
                // omit this field.
                if let Some(got) = state.as_deref()
                    && expected != got
                {
                    self.phase = Phase::Failed(Failure::Invalid);
                    self.clear();
                    return RedirectOutcome::Refused(Failure::Invalid);
                }
                self.phase = Phase::Exchanging;
                self.clear();
                RedirectOutcome::Exchange(code)
            }
            Redirect::Denied { .. } => {
                if self.is_active() {
                    self.phase = Phase::Failed(Failure::Denied);
                    self.clear();
                }
                RedirectOutcome::Refused(Failure::Denied)
            }
            Redirect::Malformed => {
                if self.is_active() {
                    self.phase = Phase::Failed(Failure::Invalid);
                    self.clear();
                }
                RedirectOutcome::Refused(Failure::Invalid)
            }
        }
    }

    /// The CSRF nonce of the attempt in flight, if any. The caller persists
    /// it so a callback arriving in a fresh process can be checked against
    /// the same attempt.
    pub fn pending_state(&self) -> Option<&str> {
        self.state.as_deref()
    }

    /// Restore the CSRF nonce of an attempt persisted by the process that
    /// began it (Windows starts the scheme handler as a fresh process). The
    /// phase is left alone: a callback still has to arrive through
    /// [`Self::on_redirect`], which performs the check and moves the phase.
    pub fn resume(&mut self, state: String, now: i64) {
        if self.state.is_none() {
            self.state = Some(state);
            self.deadline = Some(now + WAIT_TIMEOUT_SECS);
        }
    }

    /// The quarter-second clock reports its timeout through here; returns
    /// whether the phase changed (the caller repaints on it).
    pub fn tick(&mut self, now: i64) -> bool {
        if self.phase == Phase::Waiting && self.deadline.is_some_and(|at| now >= at) {
            self.phase = Phase::Failed(Failure::Timeout);
            self.clear();
            return true;
        }
        false
    }

    /// The token exchange came back empty-handed.
    pub fn exchange_failed(&mut self) {
        if self.phase == Phase::Exchanging {
            self.phase = Phase::Failed(Failure::Exchange);
        }
    }

    /// A successful exchange (or the user walking away) ends the attempt.
    pub fn finish(&mut self) {
        self.phase = Phase::Idle;
        self.clear();
    }

    /// Walk away: the login screen behind keeps its place.
    pub fn cancel(&mut self) {
        self.finish();
    }

    fn clear(&mut self) {
        self.state = None;
        self.deadline = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_700_000_000;

    #[test]
    fn authorize_url_carries_client_and_state() {
        let url = authorize_url("nonce-1");
        assert_eq!(
            url,
            format!(
                "https://bgm.tv/oauth/authorize?client_id={CLIENT_ID}&response_type=code&state=nonce-1"
            )
        );
    }

    #[test]
    fn redirect_url_is_the_registered_one() {
        assert_eq!(redirect_url(), "bangumi-rs://authorize");
        assert!(!is_redirect_url("another-client://authorize"));
    }

    #[test]
    fn parses_code_and_state() {
        let r = parse_redirect(&format!("{REDIRECT_URL}?code=abc123&state=n1"));
        assert_eq!(
            r,
            Redirect::Code {
                code: "abc123".into(),
                state: Some("n1".into())
            }
        );
    }

    #[test]
    fn parses_code_without_state() {
        let r = parse_redirect(&format!("{REDIRECT_URL}?code=abc123"));
        assert_eq!(
            r,
            Redirect::Code {
                code: "abc123".into(),
                state: None
            }
        );
    }

    #[test]
    fn parses_percent_encoded_code() {
        let r = parse_redirect(&format!("{REDIRECT_URL}?code=a%2Fb%2Bc"));
        assert_eq!(
            r,
            Redirect::Code {
                code: "a/b+c".into(),
                state: None
            }
        );
    }

    #[test]
    fn parses_denied() {
        let r = parse_redirect(&format!("{REDIRECT_URL}?error=access_denied"));
        assert_eq!(
            r,
            Redirect::Denied {
                error: "access_denied".into()
            }
        );
    }

    #[test]
    fn empty_code_is_malformed() {
        assert_eq!(
            parse_redirect(&format!("{REDIRECT_URL}?code=")),
            Redirect::Malformed
        );
        assert_eq!(parse_redirect(REDIRECT_URL), Redirect::Malformed);
    }

    #[test]
    fn other_urls_are_not_ours() {
        assert_eq!(
            parse_redirect("https://bgm.tv/oauth/authorize?code=x"),
            Redirect::NotOurs
        );
        assert_eq!(
            parse_redirect("bangumi-rs://other?code=x"),
            Redirect::NotOurs
        );
        assert_eq!(parse_redirect("plain text"), Redirect::NotOurs);
    }

    #[test]
    fn base_comparison_tolerates_case_and_slash() {
        assert!(is_redirect_url(&format!(
            "{}?code=x",
            REDIRECT_URL.to_ascii_uppercase()
        )));
        assert!(is_redirect_url(&format!("{REDIRECT_URL}/?code=x")));
        assert!(!is_redirect_url(&format!(
            "{REDIRECT_URL}.evil.example?code=x"
        )));
    }

    #[test]
    fn missing_percent_escape_stays_literal() {
        assert_eq!(percent_decode("a%zz"), "a%zz");
    }

    #[test]
    fn flow_carries_a_code_to_exchange() {
        let mut flow = LoginFlow::default();
        assert_eq!(*flow.phase(), Phase::Idle);
        let url = flow.begin("nonce-1".into(), NOW);
        assert!(url.contains("state=nonce-1"));
        assert_eq!(*flow.phase(), Phase::Waiting);
        assert!(flow.is_active());
        let outcome = flow.on_redirect(&format!("{REDIRECT_URL}?code=abc&state=nonce-1"));
        assert_eq!(outcome, RedirectOutcome::Exchange("abc".into()));
        assert_eq!(*flow.phase(), Phase::Exchanging);
    }

    #[test]
    fn mismatched_state_is_refused() {
        let mut flow = LoginFlow::default();
        flow.begin("nonce-1".into(), NOW);
        let outcome = flow.on_redirect(&format!("{REDIRECT_URL}?code=abc&state=other"));
        assert_eq!(outcome, RedirectOutcome::Refused(Failure::Invalid));
        assert_eq!(*flow.phase(), Phase::Failed(Failure::Invalid));
    }

    #[test]
    fn missing_state_echo_still_exchanges() {
        let mut flow = LoginFlow::default();
        flow.begin("nonce-1".into(), NOW);
        let outcome = flow.on_redirect(&format!("{REDIRECT_URL}?code=abc"));
        assert_eq!(outcome, RedirectOutcome::Exchange("abc".into()));
    }

    #[test]
    fn refusal_lands_in_denied() {
        let mut flow = LoginFlow::default();
        flow.begin("nonce-1".into(), NOW);
        let outcome = flow.on_redirect(&format!("{REDIRECT_URL}?error=access_denied"));
        assert_eq!(outcome, RedirectOutcome::Refused(Failure::Denied));
        assert_eq!(*flow.phase(), Phase::Failed(Failure::Denied));
    }

    #[test]
    fn timeout_flips_once() {
        let mut flow = LoginFlow::default();
        flow.begin("nonce-1".into(), NOW);
        assert!(!flow.tick(NOW + WAIT_TIMEOUT_SECS - 1));
        assert!(flow.tick(NOW + WAIT_TIMEOUT_SECS));
        assert_eq!(*flow.phase(), Phase::Failed(Failure::Timeout));
        assert!(!flow.tick(NOW + WAIT_TIMEOUT_SECS + 1));
    }

    #[test]
    fn late_redirect_after_timeout_still_exchanges() {
        let mut flow = LoginFlow::default();
        flow.begin("nonce-1".into(), NOW);
        flow.tick(NOW + WAIT_TIMEOUT_SECS);
        // The timeout cleared the in-memory nonce; a callback process
        // restores it from the persisted attempt before folding the
        // redirect (reduce does this).
        flow.resume("nonce-1".into(), NOW + WAIT_TIMEOUT_SECS);
        let outcome = flow.on_redirect(&format!("{REDIRECT_URL}?code=abc"));
        assert_eq!(outcome, RedirectOutcome::Exchange("abc".into()));
    }

    #[test]
    fn redirect_without_an_attempt_is_refused() {
        let mut flow = LoginFlow::default();
        let outcome = flow.on_redirect(&format!("{REDIRECT_URL}?code=abc"));
        assert_eq!(outcome, RedirectOutcome::Refused(Failure::Invalid));
        assert_eq!(*flow.phase(), Phase::Failed(Failure::Invalid));
        let outcome = flow.on_redirect(&format!("{REDIRECT_URL}?code=abc&state=n1"));
        assert_eq!(outcome, RedirectOutcome::Refused(Failure::Invalid));
    }

    #[test]
    fn a_fresh_process_can_resume_the_persisted_attempt() {
        // Windows delivers the redirect to a fresh process: the nonce was
        // persisted by the process that opened the browser.
        let mut flow = LoginFlow::default();
        flow.resume("nonce-1".into(), NOW);
        let outcome = flow.on_redirect(&format!("{REDIRECT_URL}?code=abc&state=nonce-1"));
        assert_eq!(outcome, RedirectOutcome::Exchange("abc".into()));
        assert_eq!(*flow.phase(), Phase::Exchanging);
    }

    #[test]
    fn a_resumed_attempt_still_refuses_another_state() {
        let mut flow = LoginFlow::default();
        flow.resume("nonce-1".into(), NOW);
        let outcome = flow.on_redirect(&format!("{REDIRECT_URL}?code=abc&state=other"));
        assert_eq!(outcome, RedirectOutcome::Refused(Failure::Invalid));
        assert_eq!(*flow.phase(), Phase::Failed(Failure::Invalid));
    }

    #[test]
    fn a_resumed_attempt_accepts_a_provider_without_state_echo() {
        let mut flow = LoginFlow::default();
        flow.resume("nonce-1".into(), NOW);
        let outcome = flow.on_redirect(&format!("{REDIRECT_URL}?code=abc"));
        assert_eq!(outcome, RedirectOutcome::Exchange("abc".into()));
    }

    #[test]
    fn exchange_failure_offers_retry() {
        let mut flow = LoginFlow::default();
        flow.begin("nonce-1".into(), NOW);
        flow.on_redirect(&format!("{REDIRECT_URL}?code=abc"));
        flow.exchange_failed();
        assert_eq!(*flow.phase(), Phase::Failed(Failure::Exchange));
    }

    #[test]
    fn cancel_returns_to_idle() {
        let mut flow = LoginFlow::default();
        flow.begin("nonce-1".into(), NOW);
        flow.cancel();
        assert_eq!(*flow.phase(), Phase::Idle);
        assert!(!flow.is_active());
    }

    #[test]
    fn other_urls_leave_the_attempt_alone() {
        let mut flow = LoginFlow::default();
        flow.begin("nonce-1".into(), NOW);
        assert_eq!(
            flow.on_redirect("https://example.com/?code=x"),
            RedirectOutcome::NotForUs
        );
        assert_eq!(*flow.phase(), Phase::Waiting);
    }

    #[test]
    fn debug_redacts_the_code() {
        let r = parse_redirect(&format!("{REDIRECT_URL}?code=super-secret&state=n"));
        let text = format!("{r:?}");
        assert!(
            !text.contains("super-secret"),
            "Debug leaked the code: {text}"
        );
    }
}
