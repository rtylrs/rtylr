use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{self, area, Arrangement, Layout, RAIL, WORKSPACE};

pub type LayoutEdit = Box<dyn FnOnce(Layout) -> Result<Layout, String> + Send + 'static>;

#[async_trait]
pub trait LayoutStore: Send + Sync {
    async fn layout(&self, user_id: i64) -> Result<Layout, String>;
    async fn update_layout(&self, user_id: i64, edit: LayoutEdit) -> Result<Layout, String>;
}

#[derive(Clone)]
pub struct PortalService {
    store: Arc<dyn LayoutStore>,
}

impl PortalService {
    pub fn new(store: Arc<dyn LayoutStore>) -> Self {
        Self { store }
    }

    pub async fn get_layout(&self, user_id: i64) -> Result<Layout, String> {
        self.store.layout(user_id).await
    }

    pub async fn save_layout(
        &self,
        user_id: i64,
        rail: Option<Arrangement>,
        workspace: Option<Arrangement>,
    ) -> Result<Layout, String> {
        self.store
            .update_layout(
                user_id,
                Box::new(move |mut saved| {
                    if let Some(sent) = rail {
                        if let Some(area) = area(RAIL) {
                            saved = saved.with(RAIL, area.stored(area.resolve(Some(&sent))));
                        }
                    }
                    if let Some(sent) = workspace {
                        if let Some(area) = area(WORKSPACE) {
                            saved = saved.with(WORKSPACE, area.stored(area.resolve(Some(&sent))));
                        }
                    }
                    Ok(saved)
                }),
            )
            .await
    }

    pub async fn reset_layout(&self, user_id: i64, name: &str) -> Result<Layout, String> {
        if name.is_empty() {
            return self
                .store
                .update_layout(user_id, Box::new(|_| Ok(Layout::default())))
                .await;
        }
        let area_name = name.to_string();
        self.store
            .update_layout(
                user_id,
                Box::new(move |saved| {
                    let Some(area) = area(&area_name) else {
                        return Err(format!("unknown area {area_name:?}; use rail or workspace"));
                    };
                    Ok(saved.with(&area_name, area.stored(area.default_arrangement())))
                }),
            )
            .await
    }

    pub async fn change_areas(
        &self,
        user_id: i64,
        edits: std::collections::HashMap<String, domain::Change>,
    ) -> Result<Layout, String> {
        for name in edits.keys() {
            if area(name).is_none() {
                return Err(format!("unknown area {name:?}; use rail or workspace"));
            }
        }
        self.store
            .update_layout(
                user_id,
                Box::new(move |mut saved| {
                    let mut changed = false;
                    let mut before = Vec::new();
                    for name in domain::AREAS {
                        let Some(change) = edits.get(*name) else {
                            continue;
                        };
                        let area = area(name).expect("known area");
                        let current = area.resolve(saved.saved(name));
                        let next = area.apply(&current, change)?;
                        changed = changed || !domain::same_arrangement(&current, &next);
                        before.push(domain::describe_order(&area, &current));
                        saved = saved.with(name, area.stored(next));
                    }
                    if !changed {
                        return Err(format!(
                            "nothing changed, so nothing moved on screen. It still reads: {} Without a group, first and last stay in the item's own group, and a slot counts the apps in the top group; to move an item between the top and the bottom group give group top or bottom, or place it before:<id> or after:<id> an item in that group. Slots count hidden items too, so to place an item among the ones on screen use before:<id> or after:<id> a visible item",
                            before.join(" ")
                        ));
                    }
                    Ok(saved)
                }),
            )
            .await
    }
}
