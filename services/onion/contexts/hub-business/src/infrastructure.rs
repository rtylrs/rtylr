use async_trait::async_trait;
use sqlx::mysql::MySqlPool;

use crate::application::BusinessRepository;
use crate::domain::{
    BusinessProfile, OwnedBusiness, PublicBusiness, PublicLocation, SlugLookupResult,
};

#[derive(Clone)]
pub struct SqlxBusinessRepository {
    pool: MySqlPool,
}

impl SqlxBusinessRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

fn public_location_slug(name: &str, id: i64) -> String {
    let mut slug = String::new();
    let mut previous_dash = false;
    for character in name.trim().to_lowercase().chars() {
        if character.is_ascii_lowercase() || character.is_ascii_digit() {
            slug.push(character);
            previous_dash = false;
        } else if !previous_dash && !slug.is_empty() {
            slug.push('-');
            previous_dash = true;
        }
    }
    let slug = slug.trim_matches('-');
    if slug.is_empty() {
        format!("branch-{id}")
    } else {
        slug.to_string()
    }
}

async fn list_hr_locations(
    pool: &MySqlPool,
    business_id: i64,
) -> Result<Vec<PublicLocation>, String> {
    let rows = sqlx::query_as::<_, (i64, String, String, String, String, i64)>(
        "SELECT CAST(id AS SIGNED), name, COALESCE(slug, ''), COALESCE(address, ''), \
                COALESCE(timezone, ''), CAST(COALESCE(is_active, FALSE) AS SIGNED) \
         FROM hr_locations WHERE business_id = ? AND is_active = TRUE \
         ORDER BY is_default DESC, name ASC LIMIT 100",
    )
    .bind(business_id)
    .fetch_all(pool)
    .await
    .map_err(|error| error.to_string())?;
    Ok(rows
        .into_iter()
        .map(
            |(id, name, slug, address, timezone, is_active)| PublicLocation {
                id,
                name,
                slug,
                address,
                timezone,
                is_active: is_active != 0,
            },
        )
        .collect())
}

async fn list_pos_locations(
    pool: &MySqlPool,
    business_id: i64,
) -> Result<Vec<(i64, String, String, bool)>, String> {
    let rows = sqlx::query_as::<_, (i64, String, String, i64)>(
        "SELECT CAST(id AS SIGNED), name, COALESCE(address, ''), \
                CAST(COALESCE(is_active, FALSE) AS SIGNED) \
         FROM pos_locations WHERE business_id = ? ORDER BY name",
    )
    .bind(business_id)
    .fetch_all(pool)
    .await
    .map_err(|error| error.to_string())?;
    Ok(rows
        .into_iter()
        .map(|(id, name, address, is_active)| (id, name, address, is_active != 0))
        .collect())
}

#[async_trait]
impl BusinessRepository for SqlxBusinessRepository {
    async fn get_profile(&self, business_id: i64) -> Result<Option<BusinessProfile>, String> {
        if business_id <= 0 {
            return Ok(None);
        }
        let row =
            sqlx::query_as::<_, (i64, String, String, String, String, String, String, String)>(
                "SELECT CAST(b.id AS SIGNED), b.name, \
                    COALESCE(NULLIF(c.site_name, ''), b.name), \
                    COALESCE(NULLIF(c.logo_url, ''), COALESCE(b.logo_url, '')), \
                    COALESCE(c.contact_email, ''), COALESCE(c.contact_number, ''), \
                    COALESCE(b.currency, 'USD'), COALESCE(b.timezone, 'UTC') \
             FROM businesses b LEFT JOIN config c ON c.business_id = b.id \
             WHERE b.id = ? AND b.is_active = TRUE LIMIT 1",
            )
            .bind(business_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        Ok(row.map(
            |(id, name, site_name, logo_url, contact_email, contact_phone, currency, timezone)| {
                BusinessProfile {
                    id,
                    name,
                    site_name,
                    logo_url,
                    contact_email,
                    contact_phone,
                    address: String::new(),
                    currency,
                    timezone,
                    plan: "free".to_string(),
                }
            },
        ))
    }

    async fn get_public_business(
        &self,
        business_id: i64,
    ) -> Result<Option<PublicBusiness>, String> {
        let row = sqlx::query_as::<_, (i64, String, String, String, String, String)>(
            "SELECT CAST(id AS SIGNED), name, COALESCE(slug, ''), COALESCE(logo_url, ''), \
                    COALESCE(currency, 'USD'), COALESCE(timezone, 'UTC') \
             FROM businesses WHERE id = ? AND is_active = TRUE ORDER BY id ASC LIMIT 1",
        )
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(row.map(
            |(id, name, slug, logo_url, currency, timezone)| PublicBusiness {
                id,
                name,
                slug,
                logo_url,
                currency,
                timezone,
            },
        ))
    }

    async fn lookup_by_slug(&self, slug: &str) -> Result<Option<SlugLookupResult>, String> {
        let business = sqlx::query_as::<_, (i64, String, String, String, String, String)>(
            "SELECT CAST(id AS SIGNED), name, COALESCE(slug, ''), COALESCE(logo_url, ''), \
                    COALESCE(currency, 'USD'), COALESCE(timezone, 'UTC') \
             FROM businesses WHERE slug = ? AND is_active = TRUE LIMIT 1",
        )
        .bind(slug)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let Some((id, name, slug, logo_url, currency, timezone)) = business else {
            return Ok(None);
        };
        let hr_result = list_hr_locations(&self.pool, id).await;
        let pos_result = list_pos_locations(&self.pool, id).await;
        let (hr_locations, hr_error) = match hr_result {
            Ok(locations) => (locations, None),
            Err(error) => (Vec::new(), Some(error)),
        };
        let pos_locations = match pos_result {
            Ok(locations) => locations,
            Err(_) => {
                if let Some(hr_error) = hr_error {
                    return Err(hr_error);
                }
                return Ok(Some(SlugLookupResult {
                    business: PublicBusiness {
                        id,
                        name,
                        slug,
                        logo_url,
                        currency,
                        timezone,
                    },
                    locations: hr_locations,
                }));
            }
        };
        let mut seen_slugs: std::collections::HashSet<String> = hr_locations
            .iter()
            .filter(|location| !location.slug.is_empty())
            .map(|location| location.slug.to_lowercase())
            .collect();
        let mut locations = hr_locations;
        for (location_id, location_name, address, is_active) in pos_locations {
            if !is_active {
                continue;
            }
            let location_slug = public_location_slug(&location_name, location_id);
            if !seen_slugs.insert(location_slug.clone()) {
                continue;
            }
            locations.push(PublicLocation {
                id: location_id,
                name: location_name,
                slug: location_slug,
                address,
                timezone: "UTC".to_string(),
                is_active: true,
            });
        }
        Ok(Some(SlugLookupResult {
            business: PublicBusiness {
                id,
                name,
                slug,
                logo_url,
                currency,
                timezone,
            },
            locations,
        }))
    }

    async fn update_slug(
        &self,
        business_id: i64,
        owner_user_id: i64,
        slug: &str,
    ) -> Result<bool, String> {
        let slug = if slug.is_empty() { None } else { Some(slug) };
        let result = sqlx::query(
            "UPDATE businesses SET slug = ? \
             WHERE id = ? AND owner_id = ? AND is_active = TRUE",
        )
        .bind(slug)
        .bind(business_id)
        .bind(owner_user_id)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(result.rows_affected() > 0)
    }

    async fn list_user_businesses(&self, user_id: i64) -> Result<Vec<OwnedBusiness>, String> {
        let rows = sqlx::query_as::<_, (i64, String, String, i64, i64, i64)>(
            "SELECT CAST(b.id AS SIGNED), b.name, COALESCE(b.logo_url, ''), \
                    CAST(COALESCE(b.parent_id, 0) AS SIGNED), \
                    CAST(COALESCE(b.is_active, FALSE) AS SIGNED), \
                    CAST(b.owner_id = ? AS SIGNED) \
             FROM ( \
                 SELECT id FROM businesses WHERE owner_id = ? \
                 UNION \
                 SELECT business_id FROM authorization_business_members \
                 WHERE user_id = ? AND status = 'active' \
             ) mine \
             JOIN businesses b ON b.id = mine.id \
             WHERE b.is_active = TRUE \
             ORDER BY b.id ASC LIMIT 100",
        )
        .bind(user_id)
        .bind(user_id)
        .bind(user_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(rows
            .into_iter()
            .map(
                |(id, name, logo_url, parent_id, is_active, is_owned)| OwnedBusiness {
                    id,
                    name,
                    logo_url,
                    parent_id,
                    is_active: is_active != 0,
                    is_owned: is_owned != 0,
                },
            )
            .collect())
    }

    async fn create_sub_business(
        &self,
        name: &str,
        owner_user_id: i64,
        parent_business_id: i64,
    ) -> Result<i64, String> {
        let mut tx = self.pool.begin().await.map_err(|error| error.to_string())?;
        let parent = if parent_business_id == 0 {
            None
        } else {
            Some(parent_business_id)
        };
        let result =
            sqlx::query("INSERT INTO businesses (name, owner_id, parent_id) VALUES (?, ?, ?)")
                .bind(name)
                .bind(owner_user_id)
                .bind(parent)
                .execute(&mut *tx)
                .await
                .map_err(|error| error.to_string())?;
        let id = result.last_insert_id() as i64;
        tx.commit().await.map_err(|error| error.to_string())?;
        Ok(id)
    }

    async fn check_sub_business_ownership(
        &self,
        owner_user_id: i64,
        parent_business_id: i64,
    ) -> Result<bool, String> {
        let count = sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM businesses \
             WHERE id = ? AND owner_id = ? AND is_active = TRUE",
        )
        .bind(parent_business_id)
        .bind(owner_user_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(count > 0)
    }

    async fn rename_business(
        &self,
        business_id: i64,
        owner_user_id: i64,
        name: &str,
    ) -> Result<bool, String> {
        let result = sqlx::query(
            "UPDATE businesses SET name = ? \
             WHERE id = ? AND owner_id = ? AND is_active = TRUE",
        )
        .bind(name)
        .bind(business_id)
        .bind(owner_user_id)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(result.rows_affected() > 0)
    }

    async fn set_business_logo(
        &self,
        business_id: i64,
        owner_user_id: i64,
        logo_url: &str,
    ) -> Result<bool, String> {
        let logo_url = if logo_url.is_empty() {
            None
        } else {
            Some(logo_url)
        };
        let result = sqlx::query(
            "UPDATE businesses SET logo_url = ? \
             WHERE id = ? AND owner_id = ? AND is_active = TRUE",
        )
        .bind(logo_url)
        .bind(business_id)
        .bind(owner_user_id)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(result.rows_affected() > 0)
    }

    async fn deactivate_business(
        &self,
        business_id: i64,
        owner_user_id: i64,
    ) -> Result<bool, String> {
        let result = sqlx::query(
            "UPDATE businesses SET is_active = FALSE \
             WHERE id = ? AND owner_id = ? AND is_active = TRUE",
        )
        .bind(business_id)
        .bind(owner_user_id)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(result.rows_affected() > 0)
    }

    async fn count_active_owned_businesses(&self, owner_user_id: i64) -> Result<i64, String> {
        sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM businesses WHERE owner_id = ? AND is_active = TRUE",
        )
        .bind(owner_user_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| error.to_string())
    }
}
