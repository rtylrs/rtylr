use super::{Caller, Workspaces};
use crate::domain::fields::{normalize, Error, Field, PERSON};
impl Workspaces {
    pub async fn field_admin(&self, c: Caller, p: i64) -> Result<(), Error> {
        if self.store.project_writer(c, p, true).await.unwrap_or(false) {
            Ok(())
        } else {
            Err(Error::Denied)
        }
    }
    pub async fn field_event(&self, c: Caller, f: &Field, kind: &str) {
        self.backplane
            .publish_as(&format!("project:{}", f.project_id), kind, f.id, c.user)
            .await;
    }
    pub async fn write_field(&self, c: Caller, mut f: Field) -> Result<Field, Error> {
        let old = if f.id != 0 {
            let current = self.store.field(c.business, f.id).await?;
            f.project_id = current.project_id;
            f.r#type = current.r#type;
            current.options
        } else {
            vec![]
        };
        self.field_admin(c, f.project_id).await?;
        let removed = normalize(&mut f, &old)?;
        if f.r#type == "person" {
            for v in &f.default_values {
                let fail = || Error::Invalid(format!("{} {PERSON}", f.name));
                let user = v.parse::<i64>().map_err(|_| fail())?;
                let access = self
                    .identity
                    .effective_access(c.business, user)
                    .await
                    .map_err(|_| fail())?;
                let person = Caller {
                    business: c.business,
                    user,
                    admin: access.is_owner || access.is_admin,
                    team: false,
                };
                if !self.store.sees_project(person, f.project_id).await {
                    return Err(fail());
                }
            }
        }
        let result = self.store.save_field(c, &f, &removed).await;
        if f.id != 0 {
            self.invalidate(c.business).await
        }
        let saved = result?;
        self.field_event(
            c,
            &saved,
            if f.id == 0 {
                "field.created"
            } else {
                "field.updated"
            },
        )
        .await;
        Ok(saved)
    }
}
