use super::{Caller, Workspaces};
use crate::domain::fields::{normalize, Error, Field, PERSON};
use voxie_contracts::contracts::flow::task::v2::types::{
    SetTaskFieldValuesResponse, TaskFieldValueInput,
};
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
        self.check_people(c, &f, &f.default_values).await?;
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
    async fn check_people(&self, c: Caller, f: &Field, values: &[String]) -> Result<(), Error> {
        if f.r#type == "person" {
            for v in values {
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
        Ok(())
    }
    pub async fn set_field_values(
        &self,
        c: Caller,
        id: i64,
        inputs: Vec<TaskFieldValueInput>,
    ) -> Result<SetTaskFieldValuesResponse, Error> {
        if inputs.len() > 50 {
            return Err(Error::Invalid(
                "At most 50 field values can be written at once".into(),
            ));
        }
        if !self.store.task_writer(c, id, false).await.unwrap_or(false) {
            return Err(Error::Denied);
        }
        let p = self
            .store
            .task_notice(c.business, id)
            .await
            .map_err(|_| Error::Denied)?
            .project;
        let fields = self.store.fields(c, p).await?;
        let writes = self.field_writes(c, &fields, inputs, false).await?;
        let result = self.store.write_values(c.business, p, id, writes).await;
        self.invalidate(c.business).await;
        let field_values = result?;
        self.task_event(c, p, id, "task.updated").await;
        Ok(SetTaskFieldValuesResponse { field_values })
    }
    pub(super) async fn field_writes<'a>(
        &self,
        c: Caller,
        fields: &'a [Field],
        inputs: Vec<TaskFieldValueInput>,
        creating: bool,
    ) -> Result<Vec<(&'a Field, TaskFieldValueInput)>, Error> {
        if inputs.len() > 50 {
            return Err(Error::Invalid(
                "At most 50 field values can be written at once".into(),
            ));
        }
        let mut writes = Vec::new();
        let mut sent = std::collections::HashMap::new();
        for mut input in inputs {
            let key = input.field_id.unwrap_or_default();
            let f = fields.iter().find(|f| f.id == key).ok_or_else(|| {
                Error::Invalid(format!("Field {key} is not a field of this task's project"))
            })?;
            crate::domain::fields::normalize_value(
                &f.name,
                &f.r#type,
                &f.options,
                &mut input.value,
                &mut input.values,
            )?;
            if !creating && f.required && input.value.is_empty() && input.values.is_empty() {
                return Err(Error::Invalid(format!("{} is required", f.name)));
            }
            self.check_people(c, f, &input.values).await?;
            if creating {
                sent.insert(key, input);
            } else {
                writes.push((f, input));
            }
        }
        if creating {
            for f in fields {
                let input = sent
                    .remove(&f.id)
                    .filter(|v| !v.value.is_empty() || !v.values.is_empty())
                    .unwrap_or_else(|| TaskFieldValueInput {
                        field_id: Some(f.id),
                        value: f.default_value.clone(),
                        values: f.default_values.clone(),
                    });
                if input.value.is_empty() && input.values.is_empty() {
                    if f.required {
                        return Err(Error::Invalid(format!("{} is required", f.name)));
                    }
                    continue;
                }
                writes.push((f, input));
            }
        }
        Ok(writes)
    }
}
