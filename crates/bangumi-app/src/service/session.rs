//! Coordinate session changes across the daily check and rejected API calls.

use super::*;

impl BgmService {
    pub(super) fn session(&self) -> &Mutex<Option<Arc<AccessToken>>> {
        self.token.get_or_init(|| {
            let token = if self.demo {
                Some(AccessToken {
                    access_token: "demo-token".into(),
                    expires: i64::MAX / 2,
                    expires_in: 604_800,
                    token_type: "Bearer".into(),
                    refresh_token: "demo-refresh".into(),
                    user_id: 1,
                    ..Default::default()
                })
            } else {
                self.store
                    .load_token_blob()
                    .and_then(|blob| serde_json::from_str(&blob).ok())
            };
            Mutex::new(token.map(Arc::new))
        })
    }

    pub(super) fn current_grant(&self) -> Result<Arc<AccessToken>> {
        self.session()
            .lock()
            .unwrap()
            .clone()
            .ok_or(CoreError::Unauthorized)
    }

    pub(super) fn with_user_cache<T>(
        &self,
        uid: i64,
        update: impl FnOnce(&mut Cache) -> T,
    ) -> Result<T> {
        let grant = self.session().lock().unwrap();
        if grant.as_ref().ok_or(CoreError::Unauthorized)?.user_id != uid {
            return Err(CoreError::TokenRefreshed);
        }
        Ok(update(&mut self.cache.lock().unwrap()))
    }

    pub(super) fn store_token(&self, token: AccessToken) -> Result<Arc<AccessToken>> {
        let _write = self.session_write.lock().unwrap();
        self.save_grant(token)
    }

    fn save_grant(&self, token: AccessToken) -> Result<Arc<AccessToken>> {
        let session = self.session();
        if !self.demo {
            let json = serde_json::to_string(&token)
                .map_err(|_| CoreError::Parse("invalid token data".into()))?;
            self.store
                .save_token_blob(&json)
                .map_err(|e| CoreError::Http(e.kind().to_string()))?;
        }
        let grant = Arc::new(token);
        let mut current = session.lock().unwrap();
        let switched = current
            .as_ref()
            .is_some_and(|old| old.user_id != grant.user_id);
        if switched {
            *self.user.lock().unwrap() = None;
            self.cache.lock().unwrap().clear_user_scoped();
        }
        *current = Some(grant.clone());
        drop(current);
        if switched {
            self.persist();
        }
        Ok(grant)
    }

    /// Remove credentials and personal cache data, preserving public entries.
    pub fn logout(&self) {
        let _write = self.session_write.lock().unwrap();
        self.clear_session();
    }

    fn clear_session(&self) {
        *self.session().lock().unwrap() = None;
        *self.user.lock().unwrap() = None;
        if !self.demo {
            self.store.delete_token_blob();
        }
        self.cache.lock().unwrap().clear_user_scoped();
        self.persist();
    }

    pub(super) fn renew_after_401(&self, rejected: &Arc<AccessToken>) -> Result<Arc<AccessToken>> {
        let mut checked = self.token_check.lock().unwrap();
        let current = self.current_grant()?;
        if !Arc::ptr_eq(&current, rejected) {
            // A concurrent 401 or daily check may have already rotated this
            // grant. Never replay the original request under another account.
            return if current.user_id == rejected.user_id {
                Ok(current)
            } else {
                Err(CoreError::TokenRefreshed)
            };
        }
        let fresh = self.refresh_token(rejected)?;
        *checked = Some((Arc::downgrade(&fresh), now_seconds()));
        Ok(fresh)
    }

    /// Both callers hold the check lock. Explicit login and logout remain
    /// independent of network latency and take priority over late answers.
    pub(super) fn refresh_token(&self, grant: &Arc<AccessToken>) -> Result<Arc<AccessToken>> {
        self.require_oauth()?;
        let result = self.exchange_refresh(grant);
        let _write = self.session_write.lock().unwrap();
        if !Arc::ptr_eq(&self.current_grant()?, grant) {
            return Err(CoreError::TokenRefreshed);
        }
        match result {
            Ok(token) if token.user_id == grant.user_id && !token.access_token.is_empty() => {
                self.save_grant(token)
            }
            Ok(_) => Err(CoreError::Parse("OAuth 响应无效".into())), // i18n-ignore
            Err(CoreError::Unauthorized) => {
                self.clear_session();
                Err(CoreError::Unauthorized)
            }
            Err(error) => Err(error),
        }
    }

    fn exchange_refresh(&self, grant: &Arc<AccessToken>) -> Result<AccessToken> {
        if grant.refresh_token.is_empty() {
            return Err(CoreError::Unauthorized);
        }
        let req = api::oauth::refresh(
            bangumi_core::CLIENT_ID,
            bangumi_core::CLIENT_SECRET,
            &grant.refresh_token,
            bangumi_core::REDIRECT_URL,
        );
        let mut retries = 4;
        loop {
            match self.transport.send(&req, None) {
                Ok(body) => {
                    let mut token = api::parse_token(&body)?;
                    token.expires = now_seconds().saturating_add(token.expires_in);
                    return Ok(token);
                }
                // A rejected refresh grant is terminal. Other failures leave
                // the session intact for a later attempt.
                Err(TransportError::Status(400 | 401, _)) => return Err(CoreError::Unauthorized),
                Err(error) if retries == 0 => return Err(map_transport(error)),
                Err(_) => {
                    retries -= 1;
                    std::thread::sleep(std::time::Duration::from_secs(1));
                    if !Arc::ptr_eq(&self.current_grant()?, grant) {
                        return Err(CoreError::TokenRefreshed);
                    }
                }
            }
        }
    }
}
