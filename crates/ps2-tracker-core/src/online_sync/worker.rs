//! Sign-in, token refresh and background uploads of the online sync.
//!
//! - Nothing happens while the sync is switched off: no keyring access and no
//!   request to the stats server (an explicit "Sign out" still revokes the
//!   stored sign-in).
//! - The refresh token is read from and written to the keyring only; the
//!   access token stays in memory. Refresh tokens are single use, so every
//!   refresh writes the new one back before the access token is used.
//! - Uploads run one after the other in the background, with their own HTTP
//!   client; Census requests and the UI never wait for them.
//! - Only sessions of the user's own characters that the server lists for the
//!   account are uploaded; squad sessions never.

use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use tokio::sync::Notify;

use super::api::{Account, ApiError, ErrorClass, LinkedCharacter, SyncApi, Token, classify};
use super::loopback::Loopback;
use super::persist::QueueCounts;
use super::queue::{Attempt, apply};
use super::secret::{SecretError, SecretStore};
use super::{LOGIN_TIMEOUT_SECS, REDIRECT_PORTS, SyncSettings, authorize_url, pkce, privacy_url};
use crate::census::SharedNames;
use crate::session::SessionConfig;
use crate::sessionfile::{MAX_FILE_BYTES, SessionFile};
use crate::store::{Store, StoreError};

/// Entries uploaded per pass at most (the server allows 60 per hour).
const PASS_LIMIT: u32 = 20;
/// Longest sleep of the background loop between two passes.
const IDLE_SECS: i64 = 60;
/// An access token this close to its end is refreshed first.
const EXPIRY_MARGIN_SECS: i64 = 60;
/// Pause before the next refresh after 403 `link_unconfirmed`.
const LINK_RETRY_SECS: i64 = 15 * 60;

pub type SecretFactory = Arc<dyn Fn(&str) -> Arc<dyn SecretStore> + Send + Sync>;
pub type BrowserOpener = Arc<dyn Fn(&str) -> Result<(), String> + Send + Sync>;
pub type ChangeHook = Arc<dyn Fn() + Send + Sync>;

/// What the worker needs from the app.
#[derive(Clone)]
pub struct Deps {
    pub store: Arc<Store>,
    pub names: SharedNames,
    /// Keyring entry for an API base (see [`super::keyring_account`]).
    pub secrets: SecretFactory,
    /// Opens a URL in the system browser.
    pub open_browser: BrowserOpener,
    /// Called after every change of the status or the queue.
    pub on_change: ChangeHook,
}

#[derive(Debug, Clone)]
enum Auth {
    /// Not looked into the keyring yet.
    Unknown,
    SignedOut,
    /// A refresh token is in the keyring; no access token yet.
    Stored,
    Active {
        access: Token,
        expires_at: i64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyringState {
    Unknown,
    Available,
    Unavailable,
}

struct Inner {
    settings: SyncSettings,
    own: HashSet<u64>,
    api: Option<SyncApi>,
    secret: Arc<dyn SecretStore>,
    auth: Auth,
    account: Option<Account>,
    keyring: KeyringState,
    keyring_error: Option<String>,
    login: Option<Arc<Notify>>,
    last_error: Option<String>,
    /// The server answered 503 `sync_disabled`/`unavailable` last time.
    server_unavailable: bool,
    ports: Vec<u16>,
    /// Counts changes of the API address. A sign-in or refresh started for
    /// one address must not hand its tokens to the next one.
    epoch: u64,
    /// Sign-ins of earlier API addresses still to be ended (revoked at their
    /// server and removed from the keyring).
    signouts: Vec<(Option<SyncApi>, Arc<dyn SecretStore>)>,
    /// No refresh before this time (403 `link_unconfirmed`: the server is
    /// asked again later, the refresh token is kept).
    refresh_paused_until: Option<i64>,
    /// The member's characters as the server listed them last (`None`: not
    /// asked yet, or the server has no character management).
    linked: Option<Vec<LinkedCharacter>>,
    /// Does the server offer character management? `None` = unknown,
    /// `Some(false)` = it answered 404 (older server: the page hides it).
    characters_supported: Option<bool>,
}

/// Everything the settings page shows.
#[derive(Debug, Clone, Serialize)]
pub struct SyncStatus {
    pub enabled: bool,
    pub api_base: String,
    pub privacy_url: Option<String>,
    /// A Discord client ID is built in or configured.
    pub client_id_available: bool,
    /// The API address is the default server.
    pub default_api: bool,
    pub keyring: KeyringState,
    pub keyring_error: Option<String>,
    /// A sign-in is stored (keyring) or active.
    pub signed_in: bool,
    pub login_pending: bool,
    pub account: Option<Account>,
    pub last_error: Option<String>,
    pub server_unavailable: bool,
    pub counts: QueueCounts,
    /// The member's characters (main, alts, pending requests), once loaded.
    pub characters: Option<Vec<LinkedCharacter>>,
    pub characters_supported: Option<bool>,
}

/// Why no access token is available.
enum NoToken {
    SignedOut,
    Failed(String),
}

pub struct SyncWorker {
    deps: Deps,
    inner: Mutex<Inner>,
    refresh_lock: tokio::sync::Mutex<()>,
    wake: Notify,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, SecretError> + Send + 'static,
) -> Result<T, SecretError> {
    tokio::task::spawn_blocking(f)
        .await
        .unwrap_or_else(|e| Err(SecretError::Failed(format!("keyring task: {e}"))))
}

impl SyncWorker {
    pub fn new(deps: Deps, settings: SyncSettings, own: HashSet<u64>) -> Arc<Self> {
        let base = settings.base();
        let secret = (deps.secrets)(&super::keyring_account(&base));
        Arc::new(Self {
            inner: Mutex::new(Inner {
                api: SyncApi::new(&base).ok(),
                settings,
                own,
                secret,
                auth: Auth::Unknown,
                account: None,
                keyring: KeyringState::Unknown,
                keyring_error: None,
                login: None,
                last_error: None,
                server_unavailable: false,
                ports: REDIRECT_PORTS.to_vec(),
                epoch: 0,
                signouts: Vec::new(),
                refresh_paused_until: None,
                linked: None,
                characters_supported: None,
            }),
            deps,
            refresh_lock: tokio::sync::Mutex::new(()),
            wake: Notify::new(),
        })
    }

    /// The current settings (tests).
    #[cfg(test)]
    fn inner_settings(&self) -> SyncSettings {
        lock(&self.inner).settings.clone()
    }

    /// Loopback ports to try (tests use port 0).
    pub fn set_ports(&self, ports: Vec<u16>) {
        lock(&self.inner).ports = ports;
    }

    /// New settings or own characters. A different API address starts over
    /// with that server's keyring entry; the sign-in at the previous address
    /// is ended on the next pass.
    pub fn configure(&self, settings: SyncSettings, own: HashSet<u64>) {
        {
            let mut i = lock(&self.inner);
            if settings.base() != i.settings.base() {
                let may_be_signed_in = match i.auth {
                    Auth::Stored | Auth::Active { .. } => true,
                    Auth::Unknown => i.settings.enabled,
                    Auth::SignedOut => false,
                };
                if may_be_signed_in || i.login.is_some() {
                    let old = (i.api.clone(), i.secret.clone());
                    i.signouts.push(old);
                }
                let base = settings.base();
                i.api = SyncApi::new(&base).ok();
                i.secret = (self.deps.secrets)(&super::keyring_account(&base));
                i.auth = Auth::Unknown;
                i.account = None;
                i.last_error = None;
                i.server_unavailable = false;
                i.refresh_paused_until = None;
                i.linked = None;
                i.characters_supported = None;
                i.epoch += 1;
            }
            i.settings = settings;
            i.own = own;
        }
        self.wake_up();
    }

    /// The status or the queue changed: tells the UI.
    fn changed(&self) {
        (self.deps.on_change)();
    }

    /// There may be something to do now (queued by the user or a session end,
    /// new settings, a sign-in): wakes the background loop as well. Results of
    /// the loop itself must not do that, or a failed pass repeats at once.
    fn wake_up(&self) {
        self.wake.notify_one();
        self.changed();
    }

    pub fn status(&self) -> SyncStatus {
        let counts = self.deps.store.sync_counts().unwrap_or_default();
        let i = lock(&self.inner);
        let base = i.settings.base();
        SyncStatus {
            enabled: i.settings.enabled,
            privacy_url: privacy_url(&base),
            api_base: base,
            client_id_available: i.settings.effective_client_id().is_some(),
            default_api: i.settings.is_default_api(),
            keyring: i.keyring,
            keyring_error: i.keyring_error.clone(),
            signed_in: matches!(i.auth, Auth::Stored | Auth::Active { .. }),
            login_pending: i.login.is_some(),
            account: i.account.clone(),
            last_error: i.last_error.clone(),
            server_unavailable: i.server_unavailable,
            counts,
            characters: i.linked.clone(),
            characters_supported: i.characters_supported,
        }
    }

    /// May a session of this character be queued at all?
    fn may_upload(i: &Inner, character_id: u64) -> Result<(), String> {
        if !i.own.contains(&character_id) {
            return Err("only sessions of your own characters are uploaded".into());
        }
        // with the character list of the server: only confirmed characters
        // (a requested alt waits for the officer)
        if let Some(list) = &i.linked {
            return match list.iter().find(|c| c.character_id == character_id) {
                Some(c) if c.confirmed() => Ok(()),
                Some(_) => Err("this character is not confirmed by an officer yet".into()),
                None => Err("this character is not linked to your ELME account".into()),
            };
        }
        if let Some(a) = &i.account
            && !a.allows(character_id)
        {
            return Err("this character is not linked to your ELME account".into());
        }
        Ok(())
    }

    /// Characters whose sessions may be uploaded: the confirmed ones of the
    /// server's character list, else those of the account.
    fn uploadable(i: &Inner) -> Option<Vec<u64>> {
        if let Some(list) = &i.linked {
            return Some(
                list.iter()
                    .filter(|c| c.confirmed())
                    .map(|c| c.character_id)
                    .collect(),
            );
        }
        i.account
            .as_ref()
            .map(|a| a.characters.iter().map(|c| c.character_id).collect())
    }

    /// A session ended: queue it if the sync is on and the character is one
    /// of the user's own (and, once known, linked to the account).
    pub fn session_finished(&self, session_id: i64, character_id: u64, now: i64) -> bool {
        {
            let i = lock(&self.inner);
            if !i.settings.enabled || Self::may_upload(&i, character_id).is_err() {
                return false;
            }
        }
        match self.deps.store.sync_enqueue(session_id, now) {
            Ok(q) => {
                if q {
                    self.wake_up();
                }
                q
            }
            Err(e) => {
                tracing::warn!(error = %e, "session not queued for online sync");
                false
            }
        }
    }

    /// "Upload now" / "Retry" for one session.
    pub fn upload_now(&self, session_id: i64, now: i64) -> Result<(), String> {
        let cid = self
            .deps
            .store
            .session_character(session_id)
            .map_err(|e| e.to_string())?
            .ok_or("session not found")?;
        {
            let i = lock(&self.inner);
            if !i.settings.enabled {
                return Err("online sync is switched off".into());
            }
            Self::may_upload(&i, cid)?;
        }
        self.deps
            .store
            .sync_enqueue(session_id, now)
            .map_err(|e| e.to_string())?;
        self.wake_up();
        Ok(())
    }

    /// "Upload existing sessions": queues every ended session of the own
    /// characters linked to the account that was never queued.
    pub fn upload_existing(&self, now: i64) -> Result<usize, String> {
        let ids: Vec<u64> = {
            let i = lock(&self.inner);
            if !i.settings.enabled {
                return Err("online sync is switched off".into());
            }
            if i.account.is_none() {
                return Err("sign in first".into());
            }
            Self::uploadable(&i)
                .unwrap_or_default()
                .into_iter()
                .filter(|c| i.own.contains(c))
                .collect()
        };
        let n = self
            .deps
            .store
            .sync_enqueue_missing(&ids, now)
            .map_err(|e| e.to_string())?;
        self.wake_up();
        Ok(n)
    }

    fn secret(&self) -> Arc<dyn SecretStore> {
        lock(&self.inner).secret.clone()
    }

    fn set_keyring(&self, r: &Result<(), SecretError>) {
        let mut i = lock(&self.inner);
        match r {
            Ok(()) => {
                i.keyring = KeyringState::Available;
                i.keyring_error = None;
            }
            Err(SecretError::Unavailable(e)) => {
                i.keyring = KeyringState::Unavailable;
                i.keyring_error = Some(e.clone());
            }
            Err(SecretError::Failed(e)) => {
                i.keyring_error = Some(e.clone());
            }
        }
    }

    /// Signs out locally: keyring entry gone, tokens forgotten.
    async fn forget_sign_in(&self, reason: Option<String>) -> Result<(), String> {
        let secret = self.secret();
        let r = blocking(move || secret.delete()).await;
        {
            let mut i = lock(&self.inner);
            i.auth = Auth::SignedOut;
            i.account = None;
            i.linked = None;
            i.last_error = reason;
        }
        self.changed();
        r.map_err(|e| e.to_string())
    }

    /// Ends the sign-ins of earlier API addresses: the refresh token goes
    /// back to the server that issued it (best effort), then the keyring
    /// entry is removed. Runs under the refresh lock, so a refresh that was
    /// still running for that address has stored its token by then.
    async fn finish_signouts(&self) {
        let pending = std::mem::take(&mut lock(&self.inner).signouts);
        if pending.is_empty() {
            return;
        }
        let _guard = self.refresh_lock.lock().await;
        for (api, secret) in pending {
            let s = secret.clone();
            if let Ok(Some(t)) = blocking(move || s.get()).await
                && let Some(api) = api
                && let Err(e) = api.logout(&Token::new(t)).await
            {
                tracing::warn!(error = %e, "sign-out at the previous API address not confirmed");
            }
            if let Err(e) = blocking(move || secret.delete()).await {
                tracing::warn!(error = %e, "sign-in of the previous API address not removed");
            }
        }
    }

    /// Looks into the keyring once (after a start or a change of server).
    async fn restore(&self) {
        if !matches!(lock(&self.inner).auth, Auth::Unknown) {
            return;
        }
        let secret = self.secret();
        let r = blocking(move || secret.get()).await;
        self.set_keyring(&r.as_ref().map(|_| ()).map_err(Clone::clone));
        {
            let mut i = lock(&self.inner);
            i.auth = match r {
                Ok(Some(_)) => Auth::Stored,
                _ => Auth::SignedOut,
            };
        }
        self.changed();
    }

    /// The client, keyring entry and epoch of the current API address, read
    /// together.
    fn target(&self) -> (Option<SyncApi>, Arc<dyn SecretStore>, u64) {
        let i = lock(&self.inner);
        (i.api.clone(), i.secret.clone(), i.epoch)
    }

    fn same_epoch(&self, epoch: u64) -> bool {
        lock(&self.inner).epoch == epoch
    }

    /// A valid access token and the client of the server it belongs to,
    /// refreshing it with the stored refresh token if needed (one refresh at
    /// a time: refresh tokens are single use). If the API address changes
    /// meanwhile, the rotated refresh token is kept in the entry of the old
    /// address and no token is returned.
    async fn access_token(&self, now: i64) -> Result<(Token, SyncApi), NoToken> {
        let _guard = self.refresh_lock.lock().await;
        let (api, secret, epoch) = {
            let i = lock(&self.inner);
            match &i.auth {
                Auth::Active { access, expires_at } if *expires_at - EXPIRY_MARGIN_SECS > now => {
                    return match &i.api {
                        Some(api) => Ok((access.clone(), api.clone())),
                        None => Err(NoToken::Failed(
                            "online sync: HTTP client not available".into(),
                        )),
                    };
                }
                Auth::SignedOut | Auth::Unknown => return Err(NoToken::SignedOut),
                _ => {}
            }
            if i.refresh_paused_until.is_some_and(|t| now < t) {
                return Err(NoToken::Failed(
                    i.last_error
                        .clone()
                        .unwrap_or_else(|| LINK_UNCONFIRMED.into()),
                ));
            }
            (i.api.clone(), i.secret.clone(), i.epoch)
        };
        let api =
            api.ok_or_else(|| NoToken::Failed("online sync: HTTP client not available".into()))?;
        let s = secret.clone();
        let stored = blocking(move || s.get()).await;
        let refresh = match stored {
            Ok(Some(t)) => Token::new(t),
            Ok(None) => {
                if self.same_epoch(epoch) {
                    lock(&self.inner).auth = Auth::SignedOut;
                    self.changed();
                }
                return Err(NoToken::SignedOut);
            }
            Err(e) => {
                if self.same_epoch(epoch) {
                    self.set_keyring(&Err(e.clone()));
                }
                return Err(NoToken::Failed(e.to_string()));
            }
        };
        match api.refresh(&refresh).await {
            Ok(r) => {
                // into the entry of the server that issued it, whatever the
                // settings say now
                let s = secret.clone();
                let new_refresh = r.refresh_token.expose().to_owned();
                if let Err(e) = blocking(move || s.set(&new_refresh)).await {
                    // the old token is dead now; without the new one the
                    // sign-in cannot continue
                    if self.same_epoch(epoch) {
                        self.set_keyring(&Err(e.clone()));
                        let _ = self
                            .forget_sign_in(Some(format!("sign-in not kept: {e}")))
                            .await;
                    }
                    return Err(NoToken::SignedOut);
                }
                {
                    let mut i = lock(&self.inner);
                    if i.epoch != epoch {
                        return Err(NoToken::Failed(
                            "the API address changed during the token refresh".into(),
                        ));
                    }
                    i.auth = Auth::Active {
                        access: r.access_token.clone(),
                        expires_at: now + r.access_expires_in.max(0),
                    };
                    i.account = Some(r.account);
                    i.server_unavailable = false;
                    i.last_error = None;
                    i.refresh_paused_until = None;
                }
                self.changed();
                Ok((r.access_token, api))
            }
            // the refresh token stays valid (not rotated): keep it and ask
            // again later instead of every pass
            Err(e) if e.status() == Some(403) && error_code(&e) == Some("link_unconfirmed") => {
                if self.same_epoch(epoch) {
                    let mut i = lock(&self.inner);
                    i.refresh_paused_until = Some(now + LINK_RETRY_SECS);
                    i.last_error = Some(LINK_UNCONFIRMED.into());
                    drop(i);
                    self.changed();
                }
                Err(NoToken::Failed(LINK_UNCONFIRMED.into()))
            }
            Err(e) if e.status() == Some(401) => {
                if self.same_epoch(epoch) {
                    let _ = self
                        .forget_sign_in(Some(
                            "your sign-in has expired or was revoked – sign in again".into(),
                        ))
                        .await;
                } else {
                    let _ = blocking(move || secret.delete()).await;
                }
                Err(NoToken::SignedOut)
            }
            Err(e) => {
                if self.same_epoch(epoch) {
                    self.note_error(&e);
                }
                Err(NoToken::Failed(e.to_string()))
            }
        }
    }

    fn note_error(&self, e: &ApiError) {
        let unavailable = matches!(e, ApiError::Status { status: 503, .. });
        {
            let mut i = lock(&self.inner);
            i.server_unavailable = unavailable;
            i.last_error = Some(if unavailable {
                "online sync is not available on the server right now".into()
            } else {
                e.to_string()
            });
        }
        self.changed();
    }

    /// The next upload must refresh first (the server refused the token).
    fn drop_access(&self) {
        let mut i = lock(&self.inner);
        if matches!(i.auth, Auth::Active { .. }) {
            i.auth = Auth::Stored;
        }
    }

    /// One pass: restores the sign-in if needed and uploads due entries.
    /// Returns the number of attempts made.
    pub async fn step(&self, now: i64) -> usize {
        self.finish_signouts().await;
        if !lock(&self.inner).settings.enabled {
            return 0;
        }
        self.restore().await;
        if !matches!(lock(&self.inner).auth, Auth::Stored | Auth::Active { .. }) {
            return 0;
        }
        let due = match self.deps.store.sync_due(now, PASS_LIMIT) {
            Ok(d) => d,
            Err(e) => {
                tracing::warn!(error = %e, "online sync queue not readable");
                return 0;
            }
        };
        if due.is_empty() {
            return 0;
        }
        let epoch = lock(&self.inner).epoch;
        // the token and the client of the same server
        let (mut token, api) = match self.access_token(now).await {
            Ok(t) => t,
            Err(_) => return 0,
        };
        // the character list once per run (pending alts must not upload);
        // an older server without it answers 404 and is not asked again
        let ask = {
            let i = lock(&self.inner);
            i.linked.is_none() && i.characters_supported != Some(false)
        };
        if ask && let Err(e) = self.load_characters(now).await {
            tracing::debug!(error = %e, "character list not loaded");
        }
        if lock(&self.inner)
            .account
            .as_ref()
            .is_some_and(|a| !a.upload_allowed)
        {
            // membership lost: uploads are closed, the queue waits
            return 0;
        }
        let mut attempts = 0;
        for d in due {
            let check = {
                let i = lock(&self.inner);
                // switched off, signed out or another server meanwhile: the
                // rest of the pass is not sent
                if !i.settings.enabled
                    || i.epoch != epoch
                    || !matches!(i.auth, Auth::Stored | Auth::Active { .. })
                {
                    return attempts;
                }
                Self::may_upload(&i, d.character_id)
            };
            let attempt = match check {
                Err(reason) => Attempt::Rejected { reason },
                Ok(()) => {
                    let body = match self.session_body(d.entry.session_id) {
                        Ok(Some(b)) => b,
                        Ok(None) => continue,
                        Err(reason) => {
                            self.record(&d, Attempt::Rejected { reason }, now);
                            continue;
                        }
                    };
                    attempts += 1;
                    let mut r = api
                        .upload(&token, d.character_id, d.started_at, body.clone())
                        .await;
                    if r.as_ref()
                        .is_err_and(|e| classify(e) == ErrorClass::Unauthorized)
                    {
                        // once: refresh and try again
                        self.drop_access();
                        match self.access_token(now).await {
                            // another server now: stop, the next pass starts over
                            Ok((_, a)) if a.base() != api.base() => return attempts,
                            Ok((t, _)) => {
                                token = t;
                                r = api.upload(&token, d.character_id, d.started_at, body).await;
                            }
                            Err(_) => return attempts,
                        }
                    }
                    match r {
                        Ok(_) => Attempt::Uploaded,
                        Err(e) => match self.judge(&e) {
                            Judged::Record(a) => a,
                            Judged::Stop(a) => {
                                if let Some(a) = a {
                                    self.record(&d, a, now);
                                }
                                return attempts;
                            }
                        },
                    }
                }
            };
            self.record(&d, attempt, now);
        }
        attempts
    }

    fn record(&self, d: &super::persist::DueEntry, a: Attempt, now: i64) {
        let e = apply(d.entry.clone(), &a, now);
        if let Err(err) = self.deps.store.sync_record(&e, d.generation, now) {
            tracing::warn!(error = %err, "online sync result not saved");
        }
        match &a {
            Attempt::Uploaded => {
                tracing::info!(session = d.entry.session_id, "session uploaded")
            }
            Attempt::Retry { reason, .. } => {
                tracing::info!(session = d.entry.session_id, %reason, "upload failed, will retry")
            }
            Attempt::Rejected { reason } => {
                tracing::warn!(session = d.entry.session_id, %reason, "upload rejected")
            }
        }
        self.changed();
    }

    /// The upload body: the session file as the export writes it.
    fn session_body(&self, session_id: i64) -> Result<Option<String>, String> {
        let s = match self
            .deps
            .store
            .load_session(session_id, SessionConfig::default())
        {
            Ok(s) => s,
            Err(StoreError::NotFound(_)) => return Ok(None),
            Err(e) => return Err(e.to_string()),
        };
        if s.ended_at.is_none() {
            return Ok(None);
        }
        let file = {
            let names = lock(&self.deps.names);
            SessionFile::new(&s, &names)
        };
        let body = serde_json::to_string(&file).map_err(|e| e.to_string())?;
        if body.len() as u64 > MAX_FILE_BYTES {
            return Err("session file larger than 25 MiB".into());
        }
        Ok(Some(body))
    }

    fn judge(&self, e: &ApiError) -> Judged {
        let code = match e {
            ApiError::Status { code, .. } => code.as_deref().unwrap_or(""),
            _ => "",
        };
        match (classify(e), e.status(), code) {
            (_, Some(403), "membership_lost") => {
                if let Some(a) = lock(&self.inner).account.as_mut() {
                    a.upload_allowed = false;
                }
                self.changed();
                Judged::Stop(None)
            }
            (_, Some(503), _) => {
                self.note_error(e);
                Judged::Stop(None)
            }
            (ErrorClass::Unauthorized, ..) => Judged::Stop(Some(Attempt::Retry {
                reason: e.to_string(),
                retry_after: None,
            })),
            (ErrorClass::Permanent, ..) => Judged::Record(Attempt::Rejected {
                reason: e.to_string(),
            }),
            (ErrorClass::Transient, status, _) => {
                let retry_after = match e {
                    ApiError::Status { retry_after, .. } => *retry_after,
                    _ => None,
                };
                let a = Attempt::Retry {
                    reason: e.to_string(),
                    retry_after,
                };
                if status == Some(429) {
                    // the limit is per account: the rest waits as well
                    Judged::Stop(Some(a))
                } else {
                    Judged::Record(a)
                }
            }
        }
    }

    /// Background loop: a pass now, then whenever something was queued or
    /// the next entry is due (at most a minute apart). Entries that are still
    /// due after a pass could not be sent (no connection, server switched off,
    /// limit reached): they wait the full minute.
    pub async fn run(self: Arc<Self>, now: fn() -> i64) {
        loop {
            let attempts = self.step(now()).await;
            let wait = match self.deps.store.sync_next_due() {
                Ok(Some(t)) if t > now() || attempts >= PASS_LIMIT as usize => {
                    (t - now()).clamp(1, IDLE_SECS)
                }
                _ => IDLE_SECS,
            };
            tokio::select! {
                _ = self.wake.notified() => {}
                _ = tokio::time::sleep(Duration::from_secs(wait as u64)) => {}
            }
        }
    }

    /// Discord sign-in: loopback listener, system browser, code exchange,
    /// refresh token into the keyring. Without a keyring nothing is sent.
    pub async fn login(&self, now: fn() -> i64) -> Result<SyncStatus, String> {
        let cancel = Arc::new(Notify::new());
        let (client_id, ports) = {
            let mut i = lock(&self.inner);
            if !i.settings.enabled {
                return Err("switch online sync on first".into());
            }
            let Some(id) = i.settings.effective_client_id() else {
                return Err("this build has no Discord client ID for online sync".into());
            };
            if i.login.is_some() {
                return Err("a sign-in is already running".into());
            }
            i.login = Some(cancel.clone());
            (id, i.ports.clone())
        };
        self.changed();
        let r = self.login_inner(&client_id, &ports, cancel, now).await;
        {
            let mut i = lock(&self.inner);
            i.login = None;
            if let Err(e) = &r {
                i.last_error = Some(e.clone());
            }
        }
        self.wake_up();
        r.map(|()| self.status())
    }

    async fn login_inner(
        &self,
        client_id: &str,
        ports: &[u16],
        cancel: Arc<Notify>,
        now: fn() -> i64,
    ) -> Result<(), String> {
        // the server and keyring entry of the address the sign-in starts with
        let (api, secret, epoch) = self.target();
        let api = api.ok_or("online sync: HTTP client not available")?;
        let s = secret.clone();
        let probe = blocking(move || s.probe()).await;
        self.set_keyring(&probe);
        if let Err(e) = probe {
            return Err(format!(
                "no keyring available, so the sign-in cannot be kept ({e}). \
                 Install or unlock a Secret Service keyring (e.g. GNOME Keyring or KWallet)."
            ));
        }
        let p = pkce::Pkce::new().map_err(|e| format!("random numbers: {e}"))?;
        let state = pkce::random_token().map_err(|e| format!("random numbers: {e}"))?;
        let lb = Loopback::bind(ports).await.map_err(|e| e.to_string())?;
        let redirect = lb.redirect_uri();
        let url = authorize_url(client_id, &redirect, &p.challenge, &state);
        (self.deps.open_browser)(&url)?;
        let code = tokio::select! {
            r = lb.wait(&state, Duration::from_secs(LOGIN_TIMEOUT_SECS)) => r.map_err(|e| e.to_string())?,
            _ = cancel.notified() => return Err("sign-in cancelled".into()),
        };
        let r = api
            .exchange(&code, &p.verifier, &redirect)
            .await
            .map_err(|e| login_error(&e))?;
        let refresh = r.refresh_token.expose().to_owned();
        let s = secret.clone();
        if let Err(e) = blocking(move || s.set(&refresh)).await {
            self.set_keyring(&Err(e.clone()));
            // do not leave a live sign-in on the server that nobody holds
            let _ = api.logout(&r.refresh_token).await;
            return Err(format!("sign-in not kept: {e}"));
        }
        {
            let mut i = lock(&self.inner);
            if i.epoch != epoch {
                // not kept: ended at the old address on the next pass; the
                // new address needs its own sign-in
                i.signouts.push((Some(api), secret));
                drop(i);
                self.changed();
                return Err("the API address changed during the sign-in – sign in again".into());
            }
            i.auth = Auth::Active {
                access: r.access_token,
                expires_at: now() + r.access_expires_in.max(0),
            };
            i.account = Some(r.account);
            i.last_error = None;
            i.server_unavailable = false;
            i.refresh_paused_until = None;
        }
        Ok(())
    }

    pub fn cancel_login(&self) {
        if let Some(c) = lock(&self.inner).login.as_ref() {
            c.notify_one();
        }
    }

    /// Signs out: revokes the sign-in on the server (best effort) and
    /// deletes the keyring entry.
    pub async fn logout(&self) -> Result<SyncStatus, String> {
        // a refresh that is still running stores its new token first; without
        // waiting for it, that token would bring the sign-in back
        let _guard = self.refresh_lock.lock().await;
        // the refresh token goes back only to the server it belongs to
        let (api, secret, _) = self.target();
        let stored = blocking(move || secret.get()).await;
        if let Ok(Some(t)) = stored
            && let Some(api) = api
            && let Err(e) = api.logout(&Token::new(t)).await
        {
            tracing::warn!(error = %e, "sign-out not confirmed by the stats server");
        }
        self.forget_sign_in(None).await?;
        Ok(self.status())
    }

    /// One authenticated call with the current access token; after a 401
    /// the token is refreshed once and the call repeated.
    async fn call<T, F, Fut>(&self, now: i64, f: F) -> Result<T, CallError>
    where
        F: Fn(SyncApi, Token) -> Fut,
        Fut: std::future::Future<Output = Result<T, ApiError>>,
    {
        if !lock(&self.inner).settings.enabled {
            return Err(CallError::Message("online sync is switched off".into()));
        }
        self.restore().await;
        let (token, api) = match self.access_token(now).await {
            Ok(t) => t,
            Err(NoToken::SignedOut) => return Err(CallError::Message("sign in first".into())),
            Err(NoToken::Failed(e)) => return Err(CallError::Message(e)),
        };
        match f(api.clone(), token).await {
            Err(e) if classify(&e) == ErrorClass::Unauthorized => {
                self.drop_access();
                let (token, api) = match self.access_token(now).await {
                    Ok(t) => t,
                    Err(NoToken::SignedOut) => {
                        return Err(CallError::Message("sign in first".into()));
                    }
                    Err(NoToken::Failed(e)) => return Err(CallError::Message(e)),
                };
                f(api, token).await.map_err(CallError::Api)
            }
            r => r.map_err(CallError::Api),
        }
    }

    /// Loads the member's characters. `Ok(None)`: the server has no
    /// character management (404); the settings page hides the section.
    pub async fn load_characters(&self, now: i64) -> Result<Option<Vec<LinkedCharacter>>, String> {
        match self
            .call(now, |api, t| async move { api.characters(&t).await })
            .await
        {
            Ok(l) => {
                // the list also limits the uploads, even with management off
                {
                    let mut i = lock(&self.inner);
                    i.linked = Some(l.characters.clone());
                    i.characters_supported = Some(l.management_enabled);
                }
                self.changed();
                Ok(l.management_enabled.then_some(l.characters))
            }
            // 404: older server; 503 `characters_disabled`: switched off there
            Err(CallError::Api(e))
                if e.status() == Some(404)
                    || (e.status() == Some(503)
                        && error_code(&e) == Some("characters_disabled")) =>
            {
                {
                    let mut i = lock(&self.inner);
                    i.linked = None;
                    i.characters_supported = Some(false);
                }
                self.changed();
                Ok(None)
            }
            Err(e) => Err(e.message()),
        }
    }

    /// Asks to link another character by name (pending until an officer
    /// confirms it), then reloads the list.
    pub async fn add_character(
        &self,
        name: &str,
        now: i64,
    ) -> Result<Option<Vec<LinkedCharacter>>, String> {
        let name = name.trim().to_owned();
        if name.is_empty() || name.len() > 32 || !name.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err("enter a PS2 character name (letters and digits only)".into());
        }
        self.call(now, |api, t| {
            let n = name.clone();
            async move { api.add_character(&t, &n).await }
        })
        .await
        .map_err(|e| e.message())?;
        self.load_characters(now).await
    }

    /// Makes a confirmed character the main one, then reloads the list.
    pub async fn set_main(
        &self,
        character_id: u64,
        now: i64,
    ) -> Result<Option<Vec<LinkedCharacter>>, String> {
        {
            let i = lock(&self.inner);
            if let Some(c) = i
                .linked
                .as_ref()
                .and_then(|l| l.iter().find(|c| c.character_id == character_id))
                && !c.confirmed()
            {
                return Err("only a confirmed character can be the main character".into());
            }
        }
        self.call(
            now,
            |api, t| async move { api.set_main(&t, character_id).await },
        )
        .await
        .map_err(|e| e.message())?;
        self.load_characters(now).await
    }

    /// Unlinks a character (or withdraws a request). The main character and
    /// the last confirmed one cannot be removed (checked here and on the
    /// server).
    pub async fn remove_character(
        &self,
        character_id: u64,
        now: i64,
    ) -> Result<Option<Vec<LinkedCharacter>>, String> {
        {
            let i = lock(&self.inner);
            if let Some(list) = &i.linked {
                removable(list, character_id)?;
            }
        }
        self.call(now, |api, t| async move {
            api.remove_character(&t, character_id).await
        })
        .await
        .map_err(|e| e.message())?;
        self.load_characters(now).await
    }

    /// Deletes the account and every uploaded session on the server, then
    /// signs out locally and forgets the local sync states.
    pub async fn delete_account(&self, now: i64) -> Result<SyncStatus, String> {
        self.restore().await;
        let (token, api) = match self.access_token(now).await {
            Ok(t) => t,
            Err(NoToken::SignedOut) => return Err("sign in first".into()),
            Err(NoToken::Failed(e)) => return Err(e),
        };
        api.delete_account(&token)
            .await
            .map_err(|e| e.to_string())?;
        if let Err(e) = self.deps.store.sync_clear() {
            tracing::warn!(error = %e, "local sync states not cleared");
        }
        self.forget_sign_in(None).await?;
        Ok(self.status())
    }
}

/// Why a character call failed.
enum CallError {
    Message(String),
    Api(ApiError),
}

impl CallError {
    /// Text for the settings page: the server's own message where it sent
    /// one, else a plain explanation of the status.
    fn message(&self) -> String {
        match self {
            CallError::Message(m) => m.clone(),
            CallError::Api(e) => character_error(e),
        }
    }
}

/// Error of a character call → message for the user.
pub fn character_error(e: &ApiError) -> String {
    if let ApiError::Status {
        message: Some(m), ..
    } = e
        && !m.is_empty()
    {
        return m.clone();
    }
    match (e.status(), error_code(e)) {
        (Some(404), Some("character_not_found")) => "no PS2 character with that name".into(),
        (Some(404), _) => "the stats server does not offer character management yet".into(),
        (Some(409), _) => "that character is already linked or requested".into(),
        (Some(403), _) => "the stats server does not allow this for your account".into(),
        (Some(400) | Some(422), _) => "the stats server refused the request".into(),
        (Some(429), _) => "too many requests – please wait a moment".into(),
        (Some(503), _) => "online sync is not available on the server right now".into(),
        _ => e.to_string(),
    }
}

/// May this character be removed? Not the main character, and not the last
/// confirmed one (pure, see the tests).
pub fn removable(list: &[LinkedCharacter], character_id: u64) -> Result<(), String> {
    let Some(c) = list.iter().find(|c| c.character_id == character_id) else {
        return Ok(());
    };
    if c.main {
        return Err(
            "the main character cannot be removed – make another one the main first".into(),
        );
    }
    if c.confirmed() && list.iter().filter(|x| x.confirmed()).count() <= 1 {
        return Err("the last confirmed character cannot be removed".into());
    }
    Ok(())
}

enum Judged {
    /// Write this result and go on with the next entry.
    Record(Attempt),
    /// Stop the pass (optionally after writing a result).
    Stop(Option<Attempt>),
}

/// Sign-in error → message for the user.
/// The server knows the account's ELME characters, but the staff has not
/// confirmed the link yet (sign-in and refresh answer 403 `link_unconfirmed`).
pub const LINK_UNCONFIRMED: &str = "your ELME character link is not confirmed yet. \
     Ask the ELME staff in the ELME Discord to confirm it; the tracker tries again later.";

fn error_code(e: &ApiError) -> Option<&str> {
    match e {
        ApiError::Status { code, .. } => code.as_deref(),
        _ => None,
    }
}

fn login_error(e: &ApiError) -> String {
    match (e.status(), error_code(e)) {
        (Some(403), Some("link_unconfirmed")) => "your ELME character link is not confirmed \
             yet. Ask the ELME staff in the ELME Discord to confirm it, then sign in again."
            .into(),
        (Some(403), _) => "your Discord account is not linked to an ELME character. \
                            Verify in the ELME Discord first, then sign in again."
            .into(),
        (Some(401), _) => "Discord did not accept the sign-in – please try again.".into(),
        (Some(503), _) => "online sync is not available on the server right now".into(),
        (Some(429), _) => "too many sign-in attempts – please wait a few minutes".into(),
        _ => e.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::super::api::mock::{Request, Response, start};
    use super::super::secret::MemorySecret;
    use super::*;
    use crate::census::NameCache;
    use crate::online_sync::queue::SyncState;
    use crate::session::Session;
    use serde_json::json;
    use std::collections::HashMap;
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicUsize, Ordering};

    const ME: u64 = 5428000000000000001;
    const SQUAD: u64 = 5428000000000000002;
    const T0: i64 = 1_790_000_000;

    fn t0() -> i64 {
        T0
    }

    fn auth(access: &str, refresh: &str) -> serde_json::Value {
        super::super::api::tests::auth_json(access, refresh)
    }

    struct Rig {
        worker: Arc<SyncWorker>,
        store: Arc<Store>,
        secret: Arc<MemorySecret>,
        changes: Arc<AtomicUsize>,
    }

    fn rig(base: &str, secret: MemorySecret, opener: BrowserOpener) -> Rig {
        let store = Arc::new(Store::in_memory().unwrap());
        let secret = Arc::new(secret);
        let s2 = secret.clone();
        let changes = Arc::new(AtomicUsize::new(0));
        let c2 = changes.clone();
        let deps = Deps {
            store: store.clone(),
            names: Arc::new(Mutex::new(NameCache::default())),
            secrets: Arc::new(move |_| s2.clone() as Arc<dyn SecretStore>),
            open_browser: opener,
            on_change: Arc::new(move || {
                c2.fetch_add(1, Ordering::Relaxed);
            }),
        };
        let settings = SyncSettings {
            enabled: true,
            api_base: base.into(),
            discord_client_id: crate::online_sync::test_snowflake('7'),
        };
        let worker = SyncWorker::new(deps, settings, HashSet::from([ME]));
        worker.set_ports(vec![0]);
        Rig {
            worker,
            store,
            secret,
            changes,
        }
    }

    fn no_browser() -> BrowserOpener {
        Arc::new(|_| Err("no browser in this test".into()))
    }

    fn ended_session(store: &Store, cid: u64, start: i64) -> i64 {
        let mut s = Session::new(cid, "Me", Some(1), start, SessionConfig::default());
        s.end(start + 600);
        store.save_session(&mut s).unwrap()
    }

    /// A browser that follows the authorization URL straight to the
    /// redirect URI with a code (Discord approved), keeping what it saw.
    fn approving_browser(seen: Arc<Mutex<Option<reqwest::Url>>>) -> BrowserOpener {
        Arc::new(move |url| {
            let u = reqwest::Url::parse(url).map_err(|e| e.to_string())?;
            *seen.lock().unwrap() = Some(u.clone());
            let q: std::collections::HashMap<_, _> = u.query_pairs().into_owned().collect();
            let target = format!("{}?code=the-code&state={}", q["redirect_uri"], q["state"]);
            tokio::spawn(async move {
                let _ = reqwest::get(target).await;
            });
            Ok(())
        })
    }

    const ALT: u64 = 5428000000000000003;

    fn characters_json() -> serde_json::Value {
        json!([
            {"character_id": ME.to_string(), "name": "Me", "faction": 3, "outfit_tag": "ELME", "main": true, "status": "confirmed"},
            {"character_id": ALT.to_string(), "name": "MyAlt", "faction": "VS", "outfit_tag": null, "main": false, "status": "pending"}
        ])
    }

    #[tokio::test]
    async fn character_management_and_pending_alts() {
        let calls = Arc::new(Mutex::new(Vec::<String>::new()));
        let c2 = calls.clone();
        let srv = start(Arc::new(move |r: &Request| {
            c2.lock().unwrap().push(format!("{} {}", r.method, r.path));
            match (r.method.as_str(), r.path.as_str()) {
                ("POST", "/auth/refresh") => Response::json(200, auth("acc-1", "ref-1")),
                ("GET", "/characters") => {
                    Response::json(200, json!({"characters": characters_json()}))
                }
                ("POST", "/characters") => Response::json(201, json!({"status": "pending"})),
                ("POST", p) if p.ends_with("/main") => Response::json(
                    409,
                    json!({"error": "not_confirmed", "message": "MyAlt is not confirmed yet"}),
                ),
                ("DELETE", _) => Response::empty(204),
                ("PUT", _) => Response::json(201, json!({})),
                _ => Response::empty(404),
            }
        }))
        .await;
        let r = rig(&srv.base, MemorySecret::default(), no_browser());
        r.secret.set("ref-0").unwrap();
        r.worker
            .configure(r.worker.inner_settings(), HashSet::from([ME, ALT]));
        let list = r.worker.load_characters(T0).await.unwrap().unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(
            (list[1].faction, list[1].status.as_str()),
            (Some(1), "pending")
        );
        assert!(list[0].main && list[0].confirmed());
        let st = r.worker.status();
        assert_eq!(st.characters_supported, Some(true));
        // a pending alt does not upload, the confirmed main does
        let alt = ended_session(&r.store, ALT, T0 - 5000);
        assert!(!r.worker.session_finished(alt, ALT, T0));
        assert!(
            r.worker
                .upload_now(alt, T0)
                .unwrap_err()
                .contains("not confirmed")
        );
        let me = ended_session(&r.store, ME, T0 - 3000);
        assert!(r.worker.session_finished(me, ME, T0));
        // add: name checked first, then sent; the list is reloaded
        assert!(r.worker.add_character("bad name!", T0).await.is_err());
        r.worker.add_character("NewAlt", T0).await.unwrap();
        // the server's message is shown as it is
        let e = r.worker.set_main(ME, T0).await.unwrap_err();
        assert_eq!(e, "MyAlt is not confirmed yet");
        // main and pending: refused locally / sent
        assert!(
            r.worker
                .remove_character(ME, T0)
                .await
                .unwrap_err()
                .contains("main character")
        );
        assert!(
            r.worker
                .set_main(ALT, T0)
                .await
                .unwrap_err()
                .contains("confirmed")
        );
        r.worker.remove_character(ALT, T0).await.unwrap();
        let c = calls.lock().unwrap().clone();
        assert!(c.contains(&"POST /characters".to_string()), "{c:?}");
        assert!(c.contains(&format!("DELETE /characters/{ALT}")), "{c:?}");
        assert!(!c.contains(&format!("DELETE /characters/{ME}")), "{c:?}");
    }

    #[tokio::test]
    async fn older_server_without_character_management() {
        let srv = start(Arc::new(|r: &Request| {
            match (r.method.as_str(), r.path.as_str()) {
                ("POST", "/auth/refresh") => Response::json(200, auth("acc-1", "ref-1")),
                _ => Response::empty(404),
            }
        }))
        .await;
        let r = rig(&srv.base, MemorySecret::default(), no_browser());
        r.secret.set("ref-0").unwrap();
        assert_eq!(r.worker.load_characters(T0).await.unwrap(), None);
        let st = r.worker.status();
        assert_eq!(st.characters_supported, Some(false));
        assert!(st.characters.is_none());
        // uploads follow the account's characters as before
        let me = ended_session(&r.store, ME, T0 - 3000);
        assert!(r.worker.session_finished(me, ME, T0));
    }

    #[tokio::test]
    async fn management_switched_off_on_the_server() {
        // Playerguide 3.15.0 shape with management_enabled false: the list
        // still limits uploads, the page shows the note instead of the section
        let srv = start(Arc::new(|r: &Request| {
            match (r.method.as_str(), r.path.as_str()) {
                ("POST", "/auth/refresh") => Response::json(200, auth("acc-1", "ref-1")),
                ("GET", "/characters") => Response::json(
                    200,
                    json!({"management_enabled": false, "characters": characters_json()}),
                ),
                _ => Response::empty(404),
            }
        }))
        .await;
        let r = rig(&srv.base, MemorySecret::default(), no_browser());
        r.secret.set("ref-0").unwrap();
        r.worker
            .configure(r.worker.inner_settings(), HashSet::from([ME, ALT]));
        assert_eq!(r.worker.load_characters(T0).await.unwrap(), None);
        assert_eq!(r.worker.status().characters_supported, Some(false));
        let alt = ended_session(&r.store, ALT, T0 - 5000);
        assert!(!r.worker.session_finished(alt, ALT, T0));
        // 503 characters_disabled: same as an older server
        let srv2 = start(Arc::new(|r: &Request| {
            match (r.method.as_str(), r.path.as_str()) {
                ("POST", "/auth/refresh") => Response::json(200, auth("acc-1", "ref-1")),
                _ => Response::json(
                    503,
                    json!({"error": "characters_disabled", "message": "off"}),
                ),
            }
        }))
        .await;
        let r2 = rig(&srv2.base, MemorySecret::default(), no_browser());
        r2.secret.set("ref-0").unwrap();
        assert_eq!(r2.worker.load_characters(T0).await.unwrap(), None);
    }

    #[test]
    fn removal_rules() {
        let c = |id, main, status: &str| LinkedCharacter {
            character_id: id,
            name: String::new(),
            faction: None,
            outfit_tag: None,
            main,
            status: status.into(),
        };
        let list = vec![
            c(1, true, "confirmed"),
            c(2, false, "confirmed"),
            c(3, false, "pending"),
        ];
        assert!(removable(&list, 1).is_err());
        assert!(removable(&list, 2).is_ok());
        assert!(removable(&list, 3).is_ok());
        let last = vec![c(2, false, "confirmed"), c(3, false, "rejected")];
        assert!(removable(&last, 2).is_err());
        assert!(removable(&last, 3).is_ok());
    }

    #[tokio::test]
    async fn sign_in_end_to_end() {
        let srv = start(Arc::new(|r: &Request| match r.path.as_str() {
            "/auth/discord" => Response::json(200, auth("acc-1", "ref-1")),
            _ => Response::empty(404),
        }))
        .await;
        let seen = Arc::new(Mutex::new(None));
        let r = rig(
            &srv.base,
            MemorySecret::default(),
            approving_browser(seen.clone()),
        );
        let st = r.worker.login(t0).await.unwrap();
        assert!(st.signed_in);
        assert_eq!(st.keyring, KeyringState::Available);
        assert!(st.account.unwrap().allows(ME));
        assert_eq!(r.secret.get().unwrap().as_deref(), Some("ref-1"));
        // the verifier sent to the server belongs to the challenge Discord got
        let url = seen.lock().unwrap().clone().unwrap();
        let q: std::collections::HashMap<_, _> = url.query_pairs().into_owned().collect();
        let reqs = srv.requests();
        assert_eq!(reqs.len(), 1);
        let body: serde_json::Value = serde_json::from_str(&reqs[0].body).unwrap();
        assert_eq!(body["code"], "the-code");
        assert_eq!(body["redirect_uri"], q["redirect_uri"]);
        assert_eq!(
            pkce::challenge(body["code_verifier"].as_str().unwrap()),
            q["code_challenge"]
        );
        assert!(q["redirect_uri"].starts_with("http://127.0.0.1:"));
        assert!(r.changes.load(Ordering::Relaxed) > 0);
    }

    #[tokio::test]
    async fn sign_in_not_linked_and_without_keyring() {
        let srv = start(Arc::new(|_: &Request| {
            Response::json(
                403,
                json!({"error": "not_linked", "message": "verify first"}),
            )
        }))
        .await;
        let r = rig(
            &srv.base,
            MemorySecret::default(),
            approving_browser(Arc::new(Mutex::new(None))),
        );
        let e = r.worker.login(t0).await.unwrap_err();
        assert!(e.contains("not linked to an ELME character"), "{e}");
        assert!(!r.worker.status().signed_in);
        assert_eq!(r.secret.get().unwrap(), None);
        // no keyring: refused before anything is sent
        let srv2 = start(Arc::new(|_: &Request| Response::empty(500))).await;
        let r = rig(&srv2.base, MemorySecret::unavailable(), no_browser());
        let e = r.worker.login(t0).await.unwrap_err();
        assert!(e.contains("no keyring"), "{e}");
        assert_eq!(r.worker.status().keyring, KeyringState::Unavailable);
        assert!(srv2.requests().is_empty());
    }

    #[tokio::test]
    async fn switched_off_means_no_request_and_no_queue() {
        let srv = start(Arc::new(|_: &Request| Response::empty(500))).await;
        let r = rig(&srv.base, MemorySecret::default(), no_browser());
        r.secret.set("ref-0").unwrap();
        let mut off = lock(&r.worker.inner).settings.clone();
        off.enabled = false;
        r.worker.configure(off, HashSet::from([ME]));
        let id = ended_session(&r.store, ME, T0);
        assert!(!r.worker.session_finished(id, ME, T0));
        assert_eq!(r.worker.step(T0).await, 0);
        assert!(r.worker.login(t0).await.is_err());
        assert!(r.worker.upload_now(id, T0).is_err());
        assert!(srv.requests().is_empty());
        assert_eq!(r.store.sync_entry(id).unwrap(), None);
    }

    #[tokio::test]
    async fn uploads_with_refresh_rotation_and_retry_on_401() {
        let puts = Arc::new(AtomicUsize::new(0));
        let p2 = puts.clone();
        let srv = start(Arc::new(move |r: &Request| {
            match (r.method.as_str(), r.path.as_str()) {
                ("POST", "/auth/refresh") if r.body.contains("ref-0") => {
                    Response::json(200, auth("acc-1", "ref-1"))
                }
                ("POST", "/auth/refresh") if r.body.contains("ref-1") => {
                    Response::json(200, auth("acc-2", "ref-2"))
                }
                ("PUT", _) => {
                    // the first access token is refused once
                    if r.header("authorization") == Some("Bearer acc-1") {
                        Response::json(401, json!({"error": "invalid_token"}))
                    } else {
                        p2.fetch_add(1, Ordering::Relaxed);
                        Response::json(201, json!({}))
                    }
                }
                _ => Response::empty(404),
            }
        }))
        .await;
        let r = rig(&srv.base, MemorySecret::default(), no_browser());
        r.secret.set("ref-0").unwrap();
        let id = ended_session(&r.store, ME, T0);
        let squad = ended_session(&r.store, SQUAD, T0);
        assert!(r.worker.session_finished(id, ME, T0 + 600));
        assert!(!r.worker.session_finished(squad, SQUAD, T0 + 600), "squad");
        assert_eq!(r.worker.step(T0 + 600).await, 1);
        assert_eq!(puts.load(Ordering::Relaxed), 1);
        let e = r.store.sync_entry(id).unwrap().unwrap();
        assert_eq!(e.state, SyncState::Synced);
        // rotated twice, the newest refresh token is stored
        assert_eq!(r.secret.get().unwrap().as_deref(), Some("ref-2"));
        let reqs = srv.requests();
        let put = reqs.iter().rfind(|q| q.method == "PUT").unwrap();
        assert_eq!(put.path, format!("/sessions/{ME}/{T0}"));
        // the body is a valid session file of that session
        let f = crate::sessionfile::from_json(&put.body).unwrap();
        f.validate(T0 + 700).unwrap();
        assert_eq!((f.session.character_id, f.session.started_at), (ME, T0));
        assert!(!reqs.iter().any(|q| q.path.contains(&SQUAD.to_string())));
        // nothing due any more: no request
        let before = srv.requests().len();
        assert_eq!(r.worker.step(T0 + 700).await, 0);
        assert_eq!(srv.requests().len(), before);
        // the account's characters drive "Upload existing sessions"
        let old = ended_session(&r.store, ME, T0 - 86_400);
        assert_eq!(r.worker.upload_existing(T0 + 800).unwrap(), 1);
        assert!(r.store.sync_entry(old).unwrap().is_some());
    }

    #[tokio::test]
    async fn rejections_rate_limits_and_server_errors() {
        let srv = start(Arc::new(|r: &Request| {
            match (r.method.as_str(), r.path.as_str()) {
                ("POST", "/auth/refresh") => Response::json(200, auth("acc", "ref")),
                ("PUT", p) if p.ends_with(&format!("/{T0}")) => Response::json(
                    422,
                    json!({"error": "path_mismatch", "message": "start differs"}),
                ),
                ("PUT", p) if p.ends_with(&format!("/{}", T0 + 1000)) => Response {
                    status: 429,
                    headers: vec![("Retry-After", "120".into())],
                    body: json!({"error": "rate_limited"}).to_string(),
                },
                ("PUT", _) => Response::empty(500),
                _ => Response::empty(404),
            }
        }))
        .await;
        let r = rig(&srv.base, MemorySecret::default(), no_browser());
        r.secret.set("ref").unwrap();
        let a = ended_session(&r.store, ME, T0);
        let b = ended_session(&r.store, ME, T0 + 1000);
        let c = ended_session(&r.store, ME, T0 + 2000);
        for id in [a, b, c] {
            r.worker.session_finished(id, ME, T0 + 3000);
        }
        r.worker.step(T0 + 3000).await;
        let ea = r.store.sync_entry(a).unwrap().unwrap();
        assert_eq!(ea.state, SyncState::Failed);
        assert!(ea.last_error.unwrap().contains("path_mismatch"));
        let eb = r.store.sync_entry(b).unwrap().unwrap();
        assert_eq!(
            (eb.state, eb.next_attempt_at),
            (SyncState::Queued, T0 + 3120)
        );
        // the rate limit stopped the pass: c was not tried
        let ec = r.store.sync_entry(c).unwrap().unwrap();
        assert_eq!((ec.attempts, ec.next_attempt_at), (0, T0 + 3000));
        // a failed entry is not retried by itself, only by "Retry"
        r.worker.step(T0 + 5000).await;
        assert_eq!(
            r.store.sync_entry(a).unwrap().unwrap().state,
            SyncState::Failed
        );
        let ec = r.store.sync_entry(c).unwrap().unwrap();
        assert_eq!(
            (ec.state, ec.attempts),
            (SyncState::Queued, 1),
            "500 = retry later"
        );
        r.worker.upload_now(a, T0 + 5000).unwrap();
        assert_eq!(
            r.store.sync_entry(a).unwrap().unwrap().state,
            SyncState::Queued
        );
        // a squad session cannot be queued by hand either
        let s = ended_session(&r.store, SQUAD, T0);
        assert!(r.worker.upload_now(s, T0).is_err());
    }

    #[tokio::test]
    async fn revoked_sign_in_and_logout() {
        let srv = start(Arc::new(|r: &Request| match r.path.as_str() {
            "/auth/refresh" => Response::json(401, json!({"error": "token_reused"})),
            "/auth/logout" => Response::empty(204),
            _ => Response::empty(404),
        }))
        .await;
        let r = rig(&srv.base, MemorySecret::default(), no_browser());
        r.secret.set("ref-old").unwrap();
        let id = ended_session(&r.store, ME, T0);
        r.worker.session_finished(id, ME, T0);
        assert_eq!(r.worker.step(T0).await, 0);
        let st = r.worker.status();
        assert!(!st.signed_in);
        assert!(st.last_error.unwrap().contains("sign in again"));
        assert_eq!(r.secret.get().unwrap(), None);
        assert_eq!(
            r.store.sync_entry(id).unwrap().unwrap().state,
            SyncState::Queued
        );
        // logout revokes on the server and clears the keyring
        r.secret.set("ref-x").unwrap();
        r.worker.logout().await.unwrap();
        assert_eq!(r.secret.get().unwrap(), None);
        let out = srv
            .requests()
            .into_iter()
            .rfind(|q| q.path == "/auth/logout")
            .unwrap();
        assert_eq!(out.body, r#"{"refresh_token":"ref-x"}"#);
    }

    #[tokio::test]
    async fn membership_lost_keeps_the_queue() {
        let srv = start(Arc::new(|r: &Request| match r.path.as_str() {
            "/auth/refresh" => {
                let mut a = auth("acc", "ref");
                a["account"]["upload_allowed"] = json!(false);
                Response::json(200, a)
            }
            _ => Response::empty(500),
        }))
        .await;
        let r = rig(&srv.base, MemorySecret::default(), no_browser());
        r.secret.set("ref").unwrap();
        let id = ended_session(&r.store, ME, T0);
        r.worker.session_finished(id, ME, T0);
        assert_eq!(r.worker.step(T0).await, 0);
        assert!(!srv.requests().iter().any(|q| q.method == "PUT"));
        let e = r.store.sync_entry(id).unwrap().unwrap();
        assert_eq!((e.state, e.attempts), (SyncState::Queued, 0));
        assert!(!r.worker.status().account.unwrap().upload_allowed);
    }

    #[tokio::test]
    async fn unconfirmed_link_keeps_the_sign_in_and_waits() {
        let srv = start(Arc::new(|r: &Request| match r.path.as_str() {
            "/auth/refresh" => Response::json(
                403,
                json!({"error": "link_unconfirmed", "message": "ask the staff"}),
            ),
            "/auth/discord" => Response::json(
                403,
                json!({"error": "link_unconfirmed", "message": "ask the staff"}),
            ),
            _ => Response::empty(500),
        }))
        .await;
        let r = rig(&srv.base, MemorySecret::default(), no_browser());
        r.secret.set("ref").unwrap();
        let id = ended_session(&r.store, ME, T0);
        r.worker.session_finished(id, ME, T0);
        assert_eq!(r.worker.step(T0).await, 0);
        // not signed out: the refresh token stays, the queue waits
        let st = r.worker.status();
        assert!(st.signed_in, "still signed in");
        assert!(st.last_error.unwrap().contains("not confirmed"));
        assert_eq!(r.secret.get().unwrap().as_deref(), Some("ref"));
        let e = r.store.sync_entry(id).unwrap().unwrap();
        assert_eq!((e.state, e.attempts), (SyncState::Queued, 0));
        let refreshes = |srv: &super::super::api::mock::MockServer| {
            srv.requests()
                .iter()
                .filter(|q| q.path == "/auth/refresh")
                .count()
        };
        assert_eq!(refreshes(&srv), 1);
        // the server is not asked again on every pass
        r.worker.step(T0 + 60).await;
        r.worker.step(T0 + LINK_RETRY_SECS - 1).await;
        assert_eq!(refreshes(&srv), 1);
        // but again after the pause
        r.worker.step(T0 + LINK_RETRY_SECS).await;
        assert_eq!(refreshes(&srv), 2);
        assert_eq!(r.secret.get().unwrap().as_deref(), Some("ref"));
        assert!(!srv.requests().iter().any(|q| q.method == "PUT"));
    }

    #[tokio::test]
    async fn sign_in_with_an_unconfirmed_link() {
        let srv = start(Arc::new(|_: &Request| {
            Response::json(403, json!({"error": "link_unconfirmed"}))
        }))
        .await;
        let r = rig(
            &srv.base,
            MemorySecret::default(),
            approving_browser(Arc::new(Mutex::new(None))),
        );
        let e = r.worker.login(t0).await.unwrap_err();
        assert!(e.contains("not confirmed"), "{e}");
        assert!(e.contains("ELME staff"), "{e}");
        assert!(!r.worker.status().signed_in);
        assert_eq!(r.secret.get().unwrap(), None);
    }

    #[tokio::test]
    async fn full_storage_fails_the_entry_without_retry() {
        let srv = start(Arc::new(|r: &Request| {
            match (r.method.as_str(), r.path.as_str()) {
                ("POST", "/auth/refresh") => {
                    let mut a = auth("acc", "ref");
                    a["account"]["storage"]["quota_bytes"] = json!(524_288_000u64);
                    Response::json(200, a)
                }
                ("PUT", _) => Response::json(
                    413,
                    json!({"error": "quota_exceeded", "message": "delete old sessions first"}),
                ),
                _ => Response::empty(404),
            }
        }))
        .await;
        let r = rig(&srv.base, MemorySecret::default(), no_browser());
        r.secret.set("ref").unwrap();
        let id = ended_session(&r.store, ME, T0);
        r.worker.session_finished(id, ME, T0);
        assert_eq!(r.worker.step(T0).await, 1);
        let e = r.store.sync_entry(id).unwrap().unwrap();
        assert_eq!(e.state, SyncState::Failed);
        assert!(e.last_error.unwrap().contains("quota_exceeded"));
        // not repeated by itself
        r.worker.step(T0 + 7200).await;
        let puts = srv.requests().iter().filter(|q| q.method == "PUT").count();
        assert_eq!(puts, 1);
        assert_eq!(
            r.worker.status().account.unwrap().storage.quota_bytes,
            Some(524_288_000)
        );
    }

    /// The app spawns these futures on its multi-threaded runtime.
    #[test]
    fn futures_are_send() {
        fn send<T: Send + 'static>(_: T) {}
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let r = rig(
                "https://example.invalid/api/v1",
                MemorySecret::default(),
                no_browser(),
            );
            send(r.worker.clone().run(t0));
            let w = r.worker.clone();
            send(async move { w.login(t0).await });
            let w = r.worker.clone();
            send(async move { w.logout().await });
            let w = r.worker.clone();
            send(async move { w.delete_account(T0).await });
        });
    }

    /// The keyring is not touched before it is needed.
    #[test]
    fn keyring_is_contacted_lazily() {
        // creating the entry must not connect (it would block and could
        // prompt while the sync is off)
        let _ = crate::online_sync::secret::KeyringSecret::new("test");
    }

    #[tokio::test]
    async fn cancel_a_running_sign_in() {
        let srv = start(Arc::new(|_: &Request| Response::empty(500))).await;
        // a browser that never comes back
        let r = rig(&srv.base, MemorySecret::default(), Arc::new(|_| Ok(())));
        let w = r.worker.clone();
        let task = tokio::spawn(async move { w.login(t0).await });
        for _ in 0..100 {
            if r.worker.status().login_pending {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        // the listener may still be starting: cancel until the task ends
        while !task.is_finished() {
            r.worker.cancel_login();
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let e = task.await.unwrap().unwrap_err();
        assert!(e.contains("cancelled"), "{e}");
        assert!(!r.worker.status().login_pending);
        assert!(srv.requests().is_empty());
    }

    /// Keyring entries per account (one per API address), for tests that
    /// switch the server.
    type SecretMap = Arc<Mutex<HashMap<String, Arc<MemorySecret>>>>;

    fn per_account_secrets() -> (SecretFactory, SecretMap) {
        let map: SecretMap = Arc::default();
        let m2 = map.clone();
        let f: SecretFactory = Arc::new(move |account| {
            m2.lock()
                .unwrap()
                .entry(account.to_owned())
                .or_default()
                .clone() as Arc<dyn SecretStore>
        });
        (f, map)
    }

    #[tokio::test]
    async fn changing_the_api_address_during_a_refresh_keeps_tokens_apart() {
        let worker: Arc<OnceLock<Arc<SyncWorker>>> = Arc::default();
        let srv_b = start(Arc::new(|_: &Request| Response::empty(500))).await;
        let base_b = srv_b.base.clone();
        let w2 = worker.clone();
        // server A rotates the refresh token, but the user switches to
        // server B while that answer is on its way
        let srv_a = start(Arc::new(move |r: &Request| match r.path.as_str() {
            "/auth/refresh" => {
                let w = w2.get().unwrap();
                let mut s = lock(&w.inner).settings.clone();
                s.api_base = base_b.clone();
                w.configure(s, HashSet::from([ME]));
                Response::json(200, auth("acc-a", "ref-a1"))
            }
            _ => Response::empty(500),
        }))
        .await;
        let (secrets, map) = per_account_secrets();
        let store = Arc::new(Store::in_memory().unwrap());
        let deps = Deps {
            store: store.clone(),
            names: Arc::new(Mutex::new(NameCache::default())),
            secrets: secrets.clone(),
            open_browser: no_browser(),
            on_change: Arc::new(|| {}),
        };
        let settings = SyncSettings {
            enabled: true,
            api_base: srv_a.base.clone(),
            discord_client_id: crate::online_sync::test_snowflake('7'),
        };
        let account_a = super::super::keyring_account(&srv_a.base);
        let account_b = super::super::keyring_account(&srv_b.base);
        secrets(&account_a).set("ref-a0").unwrap();
        let w = SyncWorker::new(deps, settings, HashSet::from([ME]));
        assert!(worker.set(w.clone()).is_ok());
        let id = ended_session(&store, ME, T0);
        assert!(w.session_finished(id, ME, T0));

        assert_eq!(w.step(T0).await, 0, "nothing uploaded during the switch");
        // the rotated token stays with server A, nothing of A is kept for B
        let get = |a: &str| map.lock().unwrap().get(a).and_then(|s| s.get().unwrap());
        assert_eq!(get(&account_a).as_deref(), Some("ref-a1"));
        assert_eq!(get(&account_b), None);
        assert!(!w.status().signed_in, "not signed in at server B");

        // the next pass ends the sign-in at server A and talks to server B
        // without any token of server A
        w.step(T0 + 1).await;
        for q in srv_b.requests() {
            let auth = q.header("authorization").unwrap_or("");
            assert!(
                !auth.contains("acc-a") && !q.body.contains("ref-a"),
                "{q:?}"
            );
        }
        assert!(srv_b.requests().is_empty(), "signed out at B: no request");
        let logout = srv_a
            .requests()
            .into_iter()
            .find(|q| q.path == "/auth/logout")
            .expect("sign-out at server A");
        assert!(logout.body.contains("ref-a1"), "{logout:?}");
        assert_eq!(get(&account_a), None, "entry of server A removed");
    }

    #[tokio::test]
    async fn changing_the_api_address_during_a_sign_in_keeps_tokens_apart() {
        let srv_a = start(Arc::new(|r: &Request| match r.path.as_str() {
            "/auth/discord" => Response::json(200, auth("acc-a", "ref-a1")),
            _ => Response::empty(500),
        }))
        .await;
        let srv_b = start(Arc::new(|_: &Request| Response::empty(500))).await;
        let worker: Arc<OnceLock<Arc<SyncWorker>>> = Arc::default();
        let (w2, base_b) = (worker.clone(), srv_b.base.clone());
        let seen = Arc::new(Mutex::new(None));
        let approve = approving_browser(seen);
        // the user switches the address while the browser is open
        let opener: BrowserOpener = Arc::new(move |url| {
            let w = w2.get().unwrap();
            let mut s = lock(&w.inner).settings.clone();
            s.api_base = base_b.clone();
            w.configure(s, HashSet::from([ME]));
            approve(url)
        });
        let (secrets, map) = per_account_secrets();
        let deps = Deps {
            store: Arc::new(Store::in_memory().unwrap()),
            names: Arc::new(Mutex::new(NameCache::default())),
            secrets,
            open_browser: opener,
            on_change: Arc::new(|| {}),
        };
        let settings = SyncSettings {
            enabled: true,
            api_base: srv_a.base.clone(),
            discord_client_id: crate::online_sync::test_snowflake('7'),
        };
        let w = SyncWorker::new(deps, settings, HashSet::from([ME]));
        w.set_ports(vec![0]);
        assert!(worker.set(w.clone()).is_ok());
        let e = w.login(t0).await.unwrap_err();
        assert!(e.contains("API address changed"), "{e}");
        // code and verifier went to the server the sign-in started with
        assert_eq!(srv_a.requests().len(), 1);
        assert!(srv_b.requests().is_empty());
        let get = |a: &str| map.lock().unwrap().get(a).and_then(|s| s.get().unwrap());
        let account_a = super::super::keyring_account(&srv_a.base);
        let account_b = super::super::keyring_account(&srv_b.base);
        assert_eq!(get(&account_b), None);
        assert!(!w.status().signed_in);
        // the next pass ends that sign-in at server A, never at B
        w.step(T0).await;
        assert_eq!(get(&account_a), None, "not kept for server A");
        assert!(srv_a.requests().iter().any(|q| q.path == "/auth/logout"));
        assert!(srv_b.requests().is_empty());
    }

    #[tokio::test]
    async fn changing_the_api_address_signs_out_at_the_previous_one() {
        let srv_a = start(Arc::new(|r: &Request| match r.path.as_str() {
            "/auth/logout" => Response::empty(204),
            _ => Response::empty(500),
        }))
        .await;
        let srv_b = start(Arc::new(|_: &Request| Response::empty(500))).await;
        let (secrets, map) = per_account_secrets();
        let deps = Deps {
            store: Arc::new(Store::in_memory().unwrap()),
            names: Arc::new(Mutex::new(NameCache::default())),
            secrets: secrets.clone(),
            open_browser: no_browser(),
            on_change: Arc::new(|| {}),
        };
        let settings = SyncSettings {
            enabled: true,
            api_base: srv_a.base.clone(),
            discord_client_id: crate::online_sync::test_snowflake('7'),
        };
        let account_a = super::super::keyring_account(&srv_a.base);
        let account_b = super::super::keyring_account(&srv_b.base);
        secrets(&account_a).set("ref-a0").unwrap();
        let w = SyncWorker::new(deps, settings.clone(), HashSet::from([ME]));
        w.step(T0).await;
        assert!(w.status().signed_in, "sign-in at A restored");

        w.configure(
            SyncSettings {
                api_base: srv_b.base.clone(),
                ..settings
            },
            HashSet::from([ME]),
        );
        w.step(T0 + 1).await;
        let get = |a: &str| map.lock().unwrap().get(a).and_then(|s| s.get().unwrap());
        assert_eq!(get(&account_a), None, "entry of server A removed");
        assert_eq!(get(&account_b), None);
        let reqs = srv_a.requests();
        assert_eq!(reqs.len(), 1, "{reqs:?}");
        assert_eq!(reqs[0].path, "/auth/logout");
        assert!(reqs[0].body.contains("ref-a0"));
        assert!(srv_b.requests().is_empty(), "nothing of A goes to B");
        let st = w.status();
        assert!(!st.signed_in);
        assert!(!st.default_api);
    }

    /// While the server is not reachable or answers 503, a waiting session is
    /// tried again about once a minute, not in a tight loop.
    #[tokio::test]
    async fn unavailable_server_is_not_asked_in_a_loop() {
        for refresh_works in [false, true] {
            let srv = start(Arc::new(move |r: &Request| match r.path.as_str() {
                "/auth/refresh" if refresh_works => Response::json(200, auth("acc-1", "ref-1")),
                "/characters" => Response::empty(404),
                _ => Response::json(503, json!({"error": "unavailable"})),
            }))
            .await;
            let r = rig(&srv.base, MemorySecret::default(), no_browser());
            r.secret.set("ref-0").unwrap();
            let id = ended_session(&r.store, ME, T0 - 3000);
            r.store.sync_enqueue(id, T0).unwrap();
            let task = tokio::spawn(r.worker.clone().run(t0));
            tokio::time::sleep(Duration::from_millis(1500)).await;
            let n = srv.requests().len();
            let expected = if refresh_works { 3 } else { 1 };
            assert_eq!(n, expected, "requests (refresh works: {refresh_works})");
            // "Upload now" does not wait for the minute
            r.worker.upload_now(id, T0).unwrap();
            tokio::time::sleep(Duration::from_millis(500)).await;
            assert_eq!(srv.requests().len(), n + 1);
            task.abort();
        }
    }

    /// Switching the sync off or signing out during a pass stops it: the
    /// sessions still waiting are not sent.
    #[tokio::test]
    async fn pass_stops_when_switched_off_or_signed_out() {
        for sign_out in [false, true] {
            let slot: Arc<OnceLock<Arc<SyncWorker>>> = Arc::default();
            let s2 = slot.clone();
            let srv = start(Arc::new(move |r: &Request| {
                match (r.method.as_str(), r.path.as_str()) {
                    ("POST", "/auth/refresh") => Response::json(200, auth("acc-1", "ref-1")),
                    ("PUT", _) => {
                        // the user acts while the first upload is running
                        let w = s2.get().unwrap();
                        if sign_out {
                            lock(&w.inner).auth = Auth::SignedOut;
                        } else {
                            let off = SyncSettings {
                                enabled: false,
                                ..w.inner_settings()
                            };
                            w.configure(off, HashSet::from([ME]));
                        }
                        Response::json(201, json!({}))
                    }
                    _ => Response::empty(404),
                }
            }))
            .await;
            let r = rig(&srv.base, MemorySecret::default(), no_browser());
            slot.set(r.worker.clone()).ok().unwrap();
            r.secret.set("ref-0").unwrap();
            for i in 0..3 {
                let id = ended_session(&r.store, ME, T0 - 3000 - i * 1000);
                r.store.sync_enqueue(id, T0).unwrap();
            }
            assert_eq!(r.worker.step(T0).await, 1);
            let puts = srv.requests().iter().filter(|r| r.method == "PUT").count();
            assert_eq!(puts, 1, "sign out: {sign_out}");
            assert_eq!(r.store.sync_counts().unwrap().queued, 2);
        }
    }

    /// "Sign out" while a token refresh is running: the new refresh token
    /// must not bring the sign-in back.
    #[tokio::test(flavor = "multi_thread")]
    async fn sign_out_during_a_refresh_stays_signed_out() {
        let (started_tx, started_rx) = std::sync::mpsc::channel();
        let (go_tx, go_rx) = std::sync::mpsc::channel::<()>();
        let (started_tx, go_rx) = (Mutex::new(started_tx), Mutex::new(go_rx));
        let srv = start(Arc::new(move |r: &Request| match r.path.as_str() {
            "/auth/refresh" => {
                lock(&started_tx).send(()).unwrap();
                let _ = lock(&go_rx).recv_timeout(Duration::from_secs(5));
                Response::json(200, auth("acc-1", "ref-1"))
            }
            "/auth/logout" => Response::empty(204),
            _ => Response::empty(404),
        }))
        .await;
        let r = rig(&srv.base, MemorySecret::default(), no_browser());
        r.secret.set("ref-0").unwrap();
        let w = r.worker.clone();
        let refresh = tokio::spawn(async move { w.load_characters(T0).await });
        tokio::task::spawn_blocking(move || started_rx.recv_timeout(Duration::from_secs(5)))
            .await
            .unwrap()
            .unwrap();
        let w = r.worker.clone();
        let mut logout = tokio::spawn(async move { w.logout().await.map(|_| ()) });
        let done = tokio::time::timeout(Duration::from_millis(500), &mut logout).await;
        go_tx.send(()).unwrap();
        if done.is_err() {
            logout.await.unwrap().unwrap();
        }
        let _ = refresh.await.unwrap();
        assert_eq!(r.secret.get().unwrap(), None);
        assert!(!r.worker.status().signed_in);
        // the token that is valid now was the one revoked
        let revoked = srv
            .requests()
            .into_iter()
            .find(|r| r.path == "/auth/logout")
            .unwrap();
        assert!(revoked.body.contains("ref-1"), "{}", revoked.body);
    }
}
