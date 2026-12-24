use super::{AuthUser, OrderObserver, Orders, Repository, APP_POS};
use crate::domain::resume::{Edit, Failure, Refusal};
use hmac::{Hmac, Mac};
use jsonwebtoken::{decode, Algorithm, DecodingKey, Validation};
use std::sync::Arc;

#[async_trait::async_trait]
pub trait EmployeeAccess: Send + Sync {
    async fn load_employee(&self, business: i64, user: i64) -> Option<AuthUser>;
}
pub struct Gate {
    key: Option<[u8; 32]>,
    access: Arc<dyn EmployeeAccess>,
}
#[derive(serde::Deserialize)]
struct Claims {
    bid: i64,
    lid: i64,
    uid: i64,
    puid: i64,
    did: i64,
    iat: i64,
    exp: i64,
}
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
        Self { key, access }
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
        if [bid, lid, uid, puid, did].iter().any(|n| *n <= 0) {
            return None;
        }
        #[derive(serde::Serialize)]
        struct Signed {
            bid: i64,
            lid: i64,
            uid: i64,
            puid: i64,
            did: i64,
            iss: &'static str,
            aud: [&'static str; 1],
            exp: i64,
            iat: i64,
        }
        let iat = chrono::Utc::now().timestamp();
        let exp = iat + 43200;
        let claims = Signed {
            bid,
            lid,
            uid,
            puid,
            did,
            iss: "rtylr-pos-operator",
            aud: ["pos-operator"],
            exp,
            iat,
        };
        let token = jsonwebtoken::encode(
            &jsonwebtoken::Header::default(),
            &claims,
            &jsonwebtoken::EncodingKey::from_secret(self.key.as_ref()?),
        )
        .ok()?;
        Some((
            token,
            chrono::DateTime::from_timestamp(exp, 0)?
                .to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        ))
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
    /// roster.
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
    fn verify_at(
        &self,
        token: &str,
        business: i64,
        device: i64,
        location: i64,
        occurred: Option<chrono::DateTime<chrono::Utc>>,
    ) -> Result<Claims, Refusal> {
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
        let now = chrono::Utc::now();
        let when = occurred.unwrap_or(now);
        let expiry = chrono::DateTime::from_timestamp(c.exp, 0).ok_or(Refusal::Invalid)?;
        if now.signed_duration_since(expiry) > chrono::Duration::days(7)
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
        if !device_at(self.user, location) {
            return Err(Refusal::Device);
        }
        if !repo.on_roster(self.business, location, c.uid, c.puid).await {
            return Err(Refusal::Denied);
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
