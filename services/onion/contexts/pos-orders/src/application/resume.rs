use super::{AuthUser, OrderObserver, Orders, Repository, APP_POS};
use crate::domain::resume::{Edit, Failure, Refusal};
use hmac::{Hmac, Mac};
use jsonwebtoken::{decode, Algorithm, DecodingKey, Validation};
use onion_platform::{
    auth::PosLocationScope,
    posoperator::{SignIn, SignIns},
};
use std::sync::Arc;

#[async_trait::async_trait]
pub trait EmployeeAccess: Send + Sync {
    async fn load_employee(&self, business: i64, user: i64) -> Option<AuthUser>;
}
pub struct Gate {
    history: Option<sqlx::MySqlPool>,
    key: Option<[u8; 32]>,
    access: Arc<dyn EmployeeAccess>,
}
#[derive(serde::Serialize, serde::Deserialize)]
struct Claims {
    bid: i64,
    lid: i64,
    uid: i64,
    puid: i64,
    did: i64,
    /// The register, in tokens issued since tills name it at sign-in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tid: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sid: Option<u64>,
    iat: i64,
    exp: i64,
}
/// How long after it ended a sign-in still names who made a late request.
const LATE_DAYS: i64 = 7;
#[derive(Clone, Copy)]
pub struct Actor {
    pub employee: i64,
    pub roster: Option<i64>,
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Unused;
    #[async_trait::async_trait]
    impl EmployeeAccess for Unused {
        async fn load_employee(&self, _: i64, _: i64) -> Option<AuthUser> {
            panic!("unexpected employee lookup")
        }
    }
    #[test]
    fn operator_is_bound_to_business_device_location_and_shift() {
        let gate = Gate::new("test-only", Arc::new(Unused));
        let (issued, expires) = gate.issue(7, 9, 8, 10, 11).unwrap();
        let claims = gate.verify(&issued, 7, 11, 9).unwrap();
        assert_eq!(
            (claims.uid, claims.puid, claims.exp - claims.iat),
            (8, 10, 43200)
        );
        assert_eq!(
            chrono::DateTime::parse_from_rfc3339(&expires)
                .unwrap()
                .timestamp(),
            claims.exp
        );
        assert!(gate.issue(7, 9, 8, 0, 11).is_none());
        let now = chrono::Utc::now().timestamp();
        let mut mac = Hmac::<sha2::Sha256>::new_from_slice(b"test-only").unwrap();
        mac.update(b"rtylr/pos-operator/v1");
        let key = jsonwebtoken::EncodingKey::from_secret(&mac.finalize().into_bytes());
        let sign = |exp| {
            jsonwebtoken::encode(&jsonwebtoken::Header::default(),&serde_json::json!({
            "iss":"rtylr-pos-operator","aud":["pos-operator"],"bid":7,"lid":9,"uid":8,"puid":10,"did":11,"iat":now-60,"exp":exp
        }),&key).unwrap()
        };
        let token = sign(now + 3600);
        let offline = sign(now - 10);
        assert!(gate.verify(&offline, 7, 11, 9).is_err());
        assert!(gate
            .verify_at(
                &offline,
                7,
                11,
                9,
                chrono::DateTime::from_timestamp(now - 30, 0)
            )
            .is_ok());
        assert!(gate
            .verify_at(
                &offline,
                7,
                11,
                9,
                chrono::DateTime::from_timestamp(now - 5, 0)
            )
            .is_err());
        assert_eq!(gate.verify(&token, 7, 11, 9).unwrap().uid, 8);
        assert!(matches!(
            gate.verified_staff(&token, 7, 11, 9, None),
            Ok((8, 10))
        ));
        assert!(matches!(
            gate.verified_staff(&offline, 7, 11, 9, None),
            Err(Refusal::Expired)
        ));
        // They were still signed in when they made the entry.
        assert!(matches!(
            gate.verified_staff(
                &offline,
                7,
                11,
                9,
                chrono::DateTime::from_timestamp(now - 30, 0)
            ),
            Ok((8, 10))
        ));
        assert!(matches!(
            gate.verified_staff(&token, 7, 11, 1, None),
            Err(Refusal::Location)
        ));
        assert!(matches!(
            gate.verify(&token, 6, 11, 9),
            Err(Refusal::Invalid)
        ));
        assert!(matches!(
            gate.verify(&token, 7, 12, 9),
            Err(Refusal::Invalid)
        ));
        assert!(matches!(
            gate.verify(&token, 7, 11, 1),
            Err(Refusal::Location)
        ));
        assert!(matches!(
            gate.verify(&sign(now - 1), 7, 11, 9),
            Err(Refusal::Expired)
        ));
        assert!(matches!(
            gate.verify(&sign(now + 43200), 7, 11, 9),
            Err(Refusal::Invalid)
        ));
    }
    #[tokio::test]
    async fn a_sign_in_names_its_register_and_outlives_its_token_only_to_be_ended() {
        let gate = Gate::new("test-only", Arc::new(Unused));
        let (token, _) = gate.issue_at(7, 9, Some(4), 8, 10, 11).unwrap();
        let sign_in = gate.sign_in(&token, 7, 11).ok().unwrap();
        assert_eq!(
            (
                sign_in.location,
                sign_in.terminal,
                sign_in.user,
                sign_in.roster
            ),
            (9, Some(4), 8, 10)
        );
        assert_eq!(gate.current(&token, 7, 11).await.unwrap(), Some(sign_in));
        assert!(gate.verify(&token, 7, 11, 9).is_ok());
        let moved = gate.at_register(&token, 7, 11, 5).await.unwrap().unwrap();
        assert_eq!(
            gate.current(&moved, 7, 11).await.unwrap(),
            Some(SignIn {
                terminal: Some(5),
                ..sign_in
            })
        );
        assert_eq!(gate.at_register(&token, 6, 11, 5).await.unwrap(), None);
        assert_eq!(gate.at_register(&token, 7, 12, 5).await.unwrap(), None);
        let (older, _) = gate.issue(7, 9, 8, 10, 11).unwrap();
        assert_eq!(gate.sign_in(&older, 7, 11).ok().unwrap().terminal, None);
        for (business, device) in [(6, 11), (7, 12)] {
            assert!(matches!(
                gate.sign_in(&token, business, device),
                Err(Refusal::Invalid)
            ));
            assert_eq!(gate.current(&token, business, device).await.unwrap(), None);
        }
        assert!(Gate::new("another", Arc::new(Unused))
            .sign_in(&token, 7, 11)
            .is_err());
        let now = chrono::Utc::now().timestamp();
        let sign = |exp: i64| {
            jsonwebtoken::encode(
                &jsonwebtoken::Header::default(),
                &serde_json::json!({"iss":"rtylr-pos-operator","aud":["pos-operator"],
                    "bid":7,"lid":9,"uid":8,"puid":10,"did":11,"iat":exp-43200,"exp":exp}),
                &jsonwebtoken::EncodingKey::from_secret(gate.key.as_ref().unwrap()),
            )
            .unwrap()
        };
        let ended = sign(now - 6 * 86400);
        assert_eq!(gate.at_register(&ended, 7, 11, 5).await.unwrap(), None);
        assert!(gate.sign_in(&ended, 7, 11).is_ok());
        assert_eq!(gate.current(&ended, 7, 11).await.unwrap(), None);
        assert!(matches!(
            gate.sign_in(&sign(now - 8 * 86400), 7, 11),
            Err(Refusal::Expired)
        ));
    }
}
impl Gate {
    pub fn new(secret: &str, access: Arc<dyn EmployeeAccess>) -> Self {
        let key = if secret.is_empty() {
            None
        } else {
            let mut mac = Hmac::<sha2::Sha256>::new_from_slice(secret.as_bytes())
                .expect("HMAC accepts any key size");
            mac.update(b"rtylr/pos-operator/v1");
            Some(mac.finalize().into_bytes().into())
        };
        Self {
            key,
            access,
            history: None,
        }
    }
    pub fn with_history(mut self, pool: sqlx::MySqlPool) -> Self {
        self.history = Some(pool);
        self
    }
    async fn signed_out(&self, sign_in: SignIn, business: i64, device: i64) -> sqlx::Result<bool> {
        match &self.history {
            Some(pool) => sign_in.signed_out(pool, business, device).await,
            None => Ok(false),
        }
    }
    /// The employee's current access in the business, as the gate judges a PIN token.
    pub async fn employee(&self, business: i64, user: i64) -> Option<AuthUser> {
        self.access.load_employee(business, user).await
    }
    pub fn issue(
        &self,
        bid: i64,
        lid: i64,
        uid: i64,
        puid: i64,
        did: i64,
    ) -> Option<(String, String)> {
        self.issue_at(bid, lid, None, uid, puid, did)
    }
    /// The token names the register too, so later requests need not say it again.
    pub fn issue_at(
        &self,
        bid: i64,
        lid: i64,
        tid: Option<i64>,
        uid: i64,
        puid: i64,
        did: i64,
    ) -> Option<(String, String)> {
        if [bid, lid, uid, puid, did].iter().any(|n| *n <= 0) {
            return None;
        }
        let iat = chrono::Utc::now().timestamp();
        let exp = iat + 43200;
        let token = self.sign(Claims {
            bid,
            lid,
            uid,
            puid,
            did,
            tid,
            sid: Some(uuid::Uuid::new_v4().as_u64_pair().1),
            iat,
            exp,
        })?;
        Some((
            token,
            chrono::DateTime::from_timestamp(exp, 0)?
                .to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        ))
    }
    fn sign(&self, claims: Claims) -> Option<String> {
        #[derive(serde::Serialize)]
        struct Signed {
            iss: &'static str,
            aud: [&'static str; 1],
            #[serde(flatten)]
            claims: Claims,
        }
        jsonwebtoken::encode(
            &jsonwebtoken::Header::default(),
            &Signed {
                iss: "rtylr-pos-operator",
                aud: ["pos-operator"],
                claims,
            },
            &jsonwebtoken::EncodingKey::from_secret(self.key.as_ref()?),
        )
        .ok()
    }
    /// The same sign-in at another register: nobody is signed in for longer, and
    /// nowhere else. The caller checks that the register is one of its location's.
    pub async fn at_register(
        &self,
        token: &str,
        business: i64,
        device: i64,
        terminal: i64,
    ) -> sqlx::Result<Option<String>> {
        if self.current(token, business, device).await?.is_none() {
            return Ok(None);
        }
        Ok(self.read(token).ok().and_then(|claims| {
            self.sign(Claims {
                tid: Some(terminal),
                ..claims
            })
        }))
    }
    #[cfg(test)]
    fn verify(
        &self,
        token: &str,
        business: i64,
        device: i64,
        location: i64,
    ) -> Result<Claims, Refusal> {
        self.verify_at(token, business, device, location, None)
    }
    /// The user and roster entry of a PIN token this gate signed for the business, device and
    /// location, checked as of when they used it. It does not ask whether they are still on the
    /// roster, nor whether they signed out since: see `not_signed_out`.
    pub fn verified_staff(
        &self,
        token: &str,
        business: i64,
        device: i64,
        location: i64,
        occurred: Option<chrono::DateTime<chrono::Utc>>,
    ) -> Result<(i64, i64), Refusal> {
        self.verify_at(token, business, device, location, occurred)
            .map(|claims| (claims.uid, claims.puid))
    }
    /// Whether the server can tell that this sign-in was not signed out. False also when it cannot
    /// read that.
    pub async fn not_signed_out(&self, token: &str, business: i64, device: i64) -> bool {
        let Ok(sign_in) = self.sign_in(token, business, device) else {
            return false;
        };
        matches!(self.signed_out(sign_in, business, device).await, Ok(false))
    }
    /// The user of a PIN token this gate signed for the business, whichever account and location it
    /// was used from and even when it has ended. It proves that the sign-in was made, not that its
    /// person is there now, so it may only label a record and never allow anything.
    pub fn signed_staff(&self, token: &str, business: i64) -> Result<i64, Refusal> {
        let c = self.read(token)?;
        if c.bid != business {
            return Err(Refusal::Invalid);
        }
        Ok(c.uid)
    }
    fn read(&self, token: &str) -> Result<Claims, Refusal> {
        let mut validation = Validation::new(Algorithm::HS256);
        validation.set_issuer(&["rtylr-pos-operator"]);
        validation.set_audience(&["pos-operator"]);
        validation.set_required_spec_claims(&["iss", "aud", "exp"]);
        validation.validate_exp = false;
        let c = decode::<Claims>(
            token,
            &DecodingKey::from_secret(self.key.as_ref().ok_or(Refusal::Unavailable)?),
            &validation,
        )
        .map_err(|_| Refusal::Invalid)?
        .claims;
        if [c.bid, c.lid, c.uid, c.puid, c.did].iter().any(|v| *v <= 0)
            || !(1..=43200).contains(&c.exp.saturating_sub(c.iat))
        {
            return Err(Refusal::Invalid);
        }
        Ok(c)
    }
    /// The sign-in a token stands for, wherever it was and even when it ended up
    /// to 7 days ago. It says who signed in, not what they may do now.
    pub fn sign_in(&self, token: &str, business: i64, device: i64) -> Result<SignIn, Refusal> {
        let c = self.read(token)?;
        if c.bid != business || c.did != device {
            return Err(Refusal::Invalid);
        }
        if chrono::Utc::now().timestamp() > c.exp.saturating_add(LATE_DAYS * 86400) {
            return Err(Refusal::Expired);
        }
        Ok(Self::sign_in_from(&c))
    }
    fn sign_in_from(c: &Claims) -> SignIn {
        SignIn {
            session_id: c.sid,
            location: c.lid,
            terminal: c.tid.filter(|id| *id > 0),
            user: c.uid,
            roster: c.puid,
            issued_at: c.iat,
            expires_at: c.exp,
        }
    }
    fn verify_at(
        &self,
        token: &str,
        business: i64,
        device: i64,
        location: i64,
        occurred: Option<chrono::DateTime<chrono::Utc>>,
    ) -> Result<Claims, Refusal> {
        let c = self.read(token)?;
        let now = chrono::Utc::now();
        let when = occurred.unwrap_or(now);
        let expiry = chrono::DateTime::from_timestamp(c.exp, 0).ok_or(Refusal::Invalid)?;
        if now.signed_duration_since(expiry) > chrono::Duration::days(LATE_DAYS)
            || when > expiry
            || when.timestamp() < c.iat.saturating_sub(600)
            || when > now + chrono::Duration::minutes(10)
        {
            return Err(Refusal::Expired);
        }
        if c.bid != business || c.did != device {
            return Err(Refusal::Invalid);
        }
        if c.lid != location {
            return Err(Refusal::Location);
        }
        Ok(c)
    }
}
#[async_trait::async_trait]
impl SignIns for Gate {
    async fn current(
        &self,
        token: &str,
        business: i64,
        device: i64,
    ) -> sqlx::Result<Option<SignIn>> {
        let Ok(sign_in) = self.sign_in(token, business, device) else {
            return Ok(None);
        };
        if sign_in.expires_at <= chrono::Utc::now().timestamp()
            || self.signed_out(sign_in, business, device).await?
        {
            return Ok(None);
        }
        Ok(Some(sign_in))
    }
}
pub struct Change<'a, T = Edit> {
    pub business: i64,
    pub user: &'a AuthUser,
    pub id: i64,
    pub edit: T,
    pub token: &'a str,
    pub gate: &'a Gate,
}
impl<T> Change<'_, T> {
    pub async fn identify(&self, repo: &dyn Repository, location: i64) -> Result<Actor, Refusal> {
        self.identify_at(repo, location)
            .await
            .map(|(actor, _)| actor)
    }
    pub async fn identify_at(
        &self,
        repo: &dyn Repository,
        location: i64,
    ) -> Result<(Actor, AuthUser), Refusal> {
        self.identify_when(repo, location, None).await
    }
    pub async fn identify_when(
        &self,
        repo: &dyn Repository,
        location: i64,
        occurred: Option<chrono::DateTime<chrono::Utc>>,
    ) -> Result<(Actor, AuthUser), Refusal> {
        if self.token.is_empty() || location <= 0 {
            return Ok((
                Actor {
                    employee: self.user.user_id,
                    roster: None,
                },
                self.user.clone(),
            ));
        }
        let c = self.gate.verify_at(
            self.token,
            self.business,
            self.user.user_id,
            location,
            occurred,
        )?;
        if self
            .gate
            .signed_out(Gate::sign_in_from(&c), self.business, self.user.user_id)
            .await
            .map_err(|_| Refusal::Unchecked)?
        {
            return Err(Refusal::Invalid);
        }
        if !device_at(self.user, location) {
            return Err(Refusal::Device);
        }
        match repo.on_roster(self.business, location, c.uid, c.puid).await {
            Ok(true) => {}
            Ok(false) => return Err(Refusal::Roster),
            Err(error) => {
                eprintln!("could not read the POS roster: {error}");
                return Err(Refusal::Unchecked);
            }
        }
        let employee = self
            .gate
            .access
            .load_employee(self.business, c.uid)
            .await
            .ok_or(Refusal::Denied)?;
        Ok((
            Actor {
                employee: c.uid,
                roster: Some(c.puid),
            },
            employee,
        ))
    }
}
/// Whether this person's Team role allows the action at the location. The till
/// asks it of whoever signed in with a PIN, not of the account it runs on.
pub fn person_may(person: &AuthUser, permission: &str, location: i64) -> bool {
    match person.pos_location_scope(permission) {
        Some(PosLocationScope::BusinessWide) => true,
        Some(PosLocationScope::Restricted(ids)) => ids.contains(&location),
        None => false,
    }
}
pub const VOID: &str = "pos:orders:void";
pub const REFUND: &str = "pos:orders:refund";
pub fn device_at(user: &AuthUser, location: i64) -> bool {
    if !user.has_app_access(APP_POS) {
        return false;
    }
    let Some(access) = &user.effective_access else {
        return false;
    };
    let scope_id = location.to_string();
    access.is_owner
        || access.is_admin
        || access.apps.iter().any(|app| {
            app.app_id == APP_POS
                && app.licensed
                && app.has_access
                && app.permission_scopes.values().any(|scopes| {
                    scopes.is_empty()
                        || scopes
                            .iter()
                            .any(|s| s.scope_type == "pos_location" && s.id == scope_id)
                })
        })
}
impl Orders {
    pub async fn reverse(
        &self,
        change: Change<'_, crate::domain::settlement::Reversal>,
        observer: &dyn OrderObserver,
    ) -> Result<Option<i64>, Failure> {
        let (business, id) = (change.business, change.id);
        let refund = self.repository.reverse(change).await?;
        if refund.is_some() {
            self.deliver_later(business, id);
        }
        if refund.is_none() {
            self.backplane
                .publish(&format!("business:{business}"), "pos:order:voided", id)
                .await;
        }
        self.invalidate_change(business).await;
        observer.changed(business, id).await;
        Ok(refund)
    }
    pub async fn adjust(
        &self,
        change: Change<'_, crate::domain::adjustments::Adjustment>,
        observer: &dyn OrderObserver,
    ) -> Result<Vec<i64>, Failure> {
        let (business, id) = (change.business, change.id);
        let children = self.repository.adjust(change).await?;
        self.invalidate_change(business).await;
        if !children.is_empty() {
            observer.changed(business, id).await;
        }
        Ok(children)
    }
    /// The driver now on the order.
    pub async fn set_driver(
        &self,
        change: Change<'_, crate::domain::driver::DriverChange>,
    ) -> Result<Option<crate::domain::driver::Driver>, Failure> {
        let (business, id) = (change.business, change.id);
        let (driver, changed) = self.repository.set_driver(change).await?;
        if changed {
            self.invalidate_change(business).await;
            self.updated(business, id).await;
        }
        Ok(driver)
    }
    async fn invalidate_change(&self, business: i64) {
        self.backplane
            .invalidate(&[
                format!("cache:order:{business}:*"),
                format!("cache:pos_audit:{business}:*"),
            ])
            .await;
    }
    pub async fn resume(
        &self,
        change: Change<'_>,
        observer: &dyn OrderObserver,
    ) -> Result<(), Failure> {
        let (business, id) = (change.business, change.id);
        self.repository.resume(change).await?;
        self.invalidate_change(business).await;
        self.backplane
            .publish(&format!("business:{business}"), "pos:order:resumed", id)
            .await;
        observer.changed(business, id).await;
        Ok(())
    }
}
