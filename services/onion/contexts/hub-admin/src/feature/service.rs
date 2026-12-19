use std::collections::HashMap;
use std::sync::Arc;

use onion_platform::backplane::Backplane;
use onion_platform::tenant::TenantResolver;

use crate::feature::domain::{Condition, EvalContext, Flag, Resolution, Rule, Target};
use crate::feature::repo::FeatureRepository;

pub const DEFAULT_VARIANT: &str = "a";
const LANDING_FLAG_KEY: &str = "landing";

#[derive(Clone)]
pub struct FeatureService {
    pub repo: FeatureRepository,
    pub backplane: Arc<Backplane>,
    pub tenant: Arc<dyn TenantResolver>,
}

fn bucket_of(salt: &str, subject: &str) -> u32 {
    let hash = format!("{salt}:{subject}")
        .bytes()
        .fold(2166136261u32, |hash, byte| {
            (hash ^ u32::from(byte)).wrapping_mul(16777619)
        });
    hash % 100
}

fn pick(primary: &str, fallback: &str) -> String {
    if primary.is_empty() {
        fallback.to_string()
    } else {
        primary.to_string()
    }
}

fn in_list(list: &str, needle: &str) -> bool {
    list.split(',').any(|part| part.trim() == needle)
}

fn num_compare(a: &str, b: &str, op: &str) -> bool {
    let (Ok(a), Ok(b)) = (a.trim().parse::<f64>(), b.trim().parse::<f64>()) else {
        return false;
    };
    match op {
        "gt" => a > b,
        "gte" => a >= b,
        "lt" => a < b,
        "lte" => a <= b,
        _ => false,
    }
}

fn match_condition(condition: &Condition, attrs: &HashMap<String, String>) -> bool {
    let present = attrs.get(&condition.attribute);
    let op = condition.operator.trim().to_lowercase();
    match op.as_str() {
        "exists" => present.is_some(),
        "" | "eq" => present.is_some_and(|value| *value == condition.value),
        "neq" => !present.is_some_and(|value| *value == condition.value),
        "in" => present.is_some_and(|value| in_list(&condition.value, value)),
        "nin" => !present.is_some_and(|value| in_list(&condition.value, value)),
        "contains" => present.is_some_and(|value| value.contains(&condition.value)),
        "prefix" => present.is_some_and(|value| value.starts_with(&condition.value)),
        "suffix" => present.is_some_and(|value| value.ends_with(&condition.value)),
        "gt" => present.is_some_and(|value| num_compare(value, &condition.value, "gt")),
        "gte" => present.is_some_and(|value| num_compare(value, &condition.value, "gte")),
        "lt" => present.is_some_and(|value| num_compare(value, &condition.value, "lt")),
        "lte" => present.is_some_and(|value| num_compare(value, &condition.value, "lte")),
        "regex" => present.is_some_and(|value| {
            regex::Regex::new(&condition.value).is_ok_and(|pattern| pattern.is_match(value))
        }),
        _ => false,
    }
}

fn match_rule(rule: &Rule, attrs: &HashMap<String, String>) -> bool {
    rule.conditions
        .iter()
        .all(|condition| match_condition(condition, attrs))
}

fn resolve_one(
    flag: &Flag,
    rules: &[Rule],
    attrs: &HashMap<String, String>,
    subject: &str,
    target: Option<&Target>,
) -> Resolution {
    if let Some(target) = target {
        let variant = if !target.variant.is_empty() {
            target.variant.clone()
        } else if target.enabled {
            flag.variant_on.clone()
        } else {
            flag.variant_off.clone()
        };
        return Resolution {
            key: flag.key.clone(),
            enabled: target.enabled,
            variant,
        };
    }
    if !flag.enabled {
        return Resolution {
            key: flag.key.clone(),
            enabled: false,
            variant: flag.variant_off.clone(),
        };
    }
    for rule in rules {
        if !match_rule(rule, attrs) {
            continue;
        }
        let variant = pick(&rule.variant, &flag.variant_on);
        if rule.rollout_percentage >= 100 {
            return Resolution {
                key: flag.key.clone(),
                enabled: true,
                variant,
            };
        }
        if rule.rollout_percentage > 0 && !subject.is_empty() {
            let salt = format!("{}:rule:{}", flag.key, rule.id);
            if (bucket_of(&salt, subject) as i32) < rule.rollout_percentage {
                return Resolution {
                    key: flag.key.clone(),
                    enabled: true,
                    variant,
                };
            }
        }
        return Resolution {
            key: flag.key.clone(),
            enabled: false,
            variant: flag.variant_off.clone(),
        };
    }
    if flag.rollout_percentage >= 100 {
        return Resolution {
            key: flag.key.clone(),
            enabled: true,
            variant: flag.variant_on.clone(),
        };
    }
    if flag.rollout_percentage <= 0 || subject.is_empty() {
        return Resolution {
            key: flag.key.clone(),
            enabled: false,
            variant: flag.variant_off.clone(),
        };
    }
    if (bucket_of(&flag.key, subject) as i32) < flag.rollout_percentage {
        Resolution {
            key: flag.key.clone(),
            enabled: true,
            variant: flag.variant_on.clone(),
        }
    } else {
        Resolution {
            key: flag.key.clone(),
            enabled: false,
            variant: flag.variant_off.clone(),
        }
    }
}

impl FeatureService {
    pub fn new(
        repo: FeatureRepository,
        backplane: Arc<Backplane>,
        tenant: Arc<dyn TenantResolver>,
    ) -> Self {
        Self {
            repo,
            backplane,
            tenant,
        }
    }

    async fn invalidate_all(&self) {
        self.backplane
            .invalidate(&["cache:feature_support:0:*".into()])
            .await;
    }

    async fn invalidate_owner(&self, owner_id: i64) {
        self.invalidate_all().await;
        if owner_id != 0 {
            self.backplane
                .invalidate(&[format!("cache:feature_support:{owner_id}:*")])
                .await;
        }
    }

    async fn resolve_uncached(
        &self,
        mut ec: EvalContext,
        strict: bool,
    ) -> Result<(HashMap<String, Resolution>, String), String> {
        let flags = self.repo.list_flags().await?;
        let mut targets: HashMap<String, Target> = HashMap::new();
        if ec.user_id != 0 {
            match self.repo.list_targets_by_owner(ec.user_id).await {
                Ok(rows) => {
                    for target in rows {
                        targets.insert(target.feature_key.clone(), target);
                    }
                }
                Err(error) if strict => return Err(error),
                Err(_) => {}
            }
        }
        let mut rules_by_flag: HashMap<String, Vec<Rule>> = HashMap::new();
        match self.repo.list_enabled_rules().await {
            Ok(all_rules) => {
                for rule in all_rules {
                    rules_by_flag
                        .entry(rule.feature_key.clone())
                        .or_default()
                        .push(rule);
                }
            }
            Err(error) if strict => return Err(error),
            Err(_) => {}
        }
        let subject = ec.subject_id();
        let mut out = HashMap::with_capacity(flags.len());
        let mut variant = DEFAULT_VARIANT.to_string();
        let mut attributes = std::mem::take(&mut ec.attributes);
        for flag in flags {
            let target = targets.get(&flag.key);
            let rules = rules_by_flag
                .get(&flag.key)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            let resolution = resolve_one(&flag, rules, &attributes, &subject, target);
            if flag.key == LANDING_FLAG_KEY {
                variant = resolution.variant.clone();
            }
            out.insert(flag.key.clone(), resolution);
            let _ = &mut attributes;
        }
        Ok((out, variant))
    }

    pub async fn resolve(
        &self,
        ec: EvalContext,
    ) -> Result<(HashMap<String, Resolution>, String), String> {
        self.resolve_uncached(ec, false).await
    }

    pub async fn user_email(&self, user_id: i64) -> Result<String, String> {
        if user_id == 0 {
            return Ok(String::new());
        }
        self.repo.get_user_email(user_id).await
    }

    pub async fn list_flags(&self) -> Result<Vec<Flag>, String> {
        self.repo.list_flags().await
    }

    pub async fn upsert_flag(&self, mut flag: Flag) -> Result<(), String> {
        flag.rollout_percentage = flag.rollout_percentage.clamp(0, 100);
        flag.variant_on = pick(&flag.variant_on, "b");
        flag.variant_off = pick(&flag.variant_off, DEFAULT_VARIANT);
        self.repo.upsert_flag(&flag).await?;
        self.invalidate_all().await;
        Ok(())
    }

    pub async fn delete_flag(&self, key: &str) -> Result<(), String> {
        self.repo.delete_flag(key).await?;
        self.invalidate_all().await;
        Ok(())
    }

    pub async fn list_targets(&self, key: &str) -> Result<Vec<Target>, String> {
        let key = key.trim();
        self.repo.list_targets_by_key(key).await
    }

    pub async fn upsert_target(&self, target: Target) -> Result<(), String> {
        self.repo.upsert_target(&target).await?;
        self.invalidate_owner(target.owner_id).await;
        Ok(())
    }

    pub async fn delete_target(&self, key: &str, owner_id: i64) -> Result<(), String> {
        self.repo.delete_target(key, owner_id).await?;
        self.invalidate_owner(owner_id).await;
        Ok(())
    }

    pub async fn list_rules(&self, key: &str) -> Result<Vec<Rule>, String> {
        let key = key.trim();
        self.repo.list_rules_by_key(key).await
    }

    pub async fn create_rule(&self, mut rule: Rule) -> Result<i64, String> {
        rule.rollout_percentage = rule.rollout_percentage.clamp(0, 100);
        rule.variant = pick(&rule.variant, "b");
        let id = self.repo.create_rule(&rule).await?;
        self.invalidate_all().await;
        Ok(id)
    }

    pub async fn update_rule(&self, mut rule: Rule) -> Result<(), String> {
        rule.rollout_percentage = rule.rollout_percentage.clamp(0, 100);
        rule.variant = pick(&rule.variant, "b");
        self.repo.update_rule(&rule).await?;
        if let Err(error) = self
            .repo
            .replace_rule_conditions(rule.id, &rule.conditions)
            .await
        {
            self.invalidate_all().await;
            return Err(error);
        }
        self.invalidate_all().await;
        Ok(())
    }

    pub async fn delete_rule(&self, id: i64) -> Result<(), String> {
        self.repo.delete_rule(id).await?;
        self.invalidate_all().await;
        Ok(())
    }
}
