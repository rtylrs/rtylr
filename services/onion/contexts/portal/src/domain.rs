use std::collections::HashSet;

use serde::{Deserialize, Serialize};

pub const RAIL: &str = "rail";
pub const WORKSPACE: &str = "workspace";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Item {
    pub id: &'static str,
    pub label: &'static str,
    pub required: bool,
    pub bottom: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct Area {
    pub name: &'static str,
    pub description: &'static str,
    pub items: &'static [Item],
}

const RAIL_ITEMS: &[Item] = &[
    Item {
        id: "home",
        label: "Home",
        required: true,
        bottom: false,
    },
    Item {
        id: "insights",
        label: "Insights",
        required: false,
        bottom: false,
    },
    Item {
        id: "flow",
        label: "Work",
        required: false,
        bottom: false,
    },
    Item {
        id: "crm",
        label: "CRM",
        required: false,
        bottom: false,
    },
    Item {
        id: "erp",
        label: "Operations",
        required: false,
        bottom: false,
    },
    Item {
        id: "finance",
        label: "Finance",
        required: false,
        bottom: false,
    },
    Item {
        id: "hr",
        label: "HR",
        required: false,
        bottom: false,
    },
    Item {
        id: "menu",
        label: "Menu",
        required: false,
        bottom: false,
    },
    Item {
        id: "pos",
        label: "POS",
        required: false,
        bottom: false,
    },
    Item {
        id: "rennili",
        label: "Rennili",
        required: false,
        bottom: false,
    },
    Item {
        id: "automations",
        label: "Automations",
        required: false,
        bottom: false,
    },
    Item {
        id: "caret",
        label: "Caret",
        required: false,
        bottom: true,
    },
    Item {
        id: "settings",
        label: "Settings",
        required: true,
        bottom: true,
    },
    Item {
        id: "profile",
        label: "Profile",
        required: true,
        bottom: true,
    },
];

const WORKSPACE_ITEMS: &[Item] = &[
    Item {
        id: "dashboard",
        label: "Home",
        required: true,
        bottom: false,
    },
    Item {
        id: "team",
        label: "Team",
        required: false,
        bottom: false,
    },
    Item {
        id: "groups",
        label: "Groups",
        required: false,
        bottom: false,
    },
    Item {
        id: "roles",
        label: "Permissions",
        required: false,
        bottom: false,
    },
    Item {
        id: "auditLog",
        label: "Audit Log",
        required: false,
        bottom: false,
    },
    Item {
        id: "tillHistory",
        label: "Till history",
        required: false,
        bottom: false,
    },
    Item {
        id: "extensions",
        label: "Extensions",
        required: false,
        bottom: false,
    },
];

pub const AREAS: &[&str] = &[RAIL, WORKSPACE];

pub fn area(name: &str) -> Option<Area> {
    match name.trim().to_lowercase().as_str() {
        RAIL => Some(Area {
            name: "App bar",
            description: "the column of app icons on the far left of the Portal",
            items: RAIL_ITEMS,
        }),
        WORKSPACE => Some(Area {
            name: "Workspace sidebar",
            description: "the list of pages beside the app bar on Home",
            items: WORKSPACE_ITEMS,
        }),
        _ => None,
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Arrangement {
    #[serde(default)]
    pub top: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bottom: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hidden: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Layout {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rail: Option<Arrangement>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace: Option<Arrangement>,
}

impl Layout {
    pub fn saved(&self, area: &str) -> Option<&Arrangement> {
        if area == RAIL {
            self.rail.as_ref()
        } else {
            self.workspace.as_ref()
        }
    }

    pub fn with(mut self, area: &str, arrangement: Option<Arrangement>) -> Self {
        if area == RAIL {
            self.rail = arrangement;
        } else {
            self.workspace = arrangement;
        }
        self
    }

    pub fn empty(&self) -> bool {
        self.rail.is_none() && self.workspace.is_none()
    }
}

#[derive(Debug, Clone, Default)]
pub struct Move {
    pub id: String,
    pub group: String,
    pub position: String,
}

#[derive(Debug, Clone, Default)]
pub struct Change {
    pub moves: Vec<Move>,
    pub hide: Vec<String>,
    pub show: Vec<String>,
}

impl Area {
    pub fn has_bottom(&self) -> bool {
        self.items.iter().any(|item| item.bottom)
    }

    pub fn lookup(&self, name: &str) -> Option<&'static Item> {
        let name = name.trim();
        let lowered = name.to_lowercase();
        self.items
            .iter()
            .find(|item| item.id.to_lowercase() == lowered || item.label.to_lowercase() == lowered)
    }

    pub fn label(&self, id: &str) -> String {
        self.lookup(id)
            .map(|item| item.label.to_string())
            .unwrap_or_else(|| id.to_string())
    }

    pub fn default_arrangement(&self) -> Arrangement {
        let mut out = Arrangement::default();
        for item in self.items {
            if item.bottom {
                out.bottom.push(item.id.to_string());
            } else {
                out.top.push(item.id.to_string());
            }
        }
        out
    }

    pub fn resolve(&self, saved: Option<&Arrangement>) -> Arrangement {
        let Some(saved) = saved else {
            return self.default_arrangement();
        };
        let mut placed = HashSet::new();
        let mut out = Arrangement::default();
        for id in &saved.top {
            if let Some(item) = self.lookup(id) {
                if placed.insert(item.id) {
                    out.top.push(item.id.to_string());
                }
            }
        }
        if self.has_bottom() {
            for id in &saved.bottom {
                if let Some(item) = self.lookup(id) {
                    if placed.insert(item.id) {
                        out.bottom.push(item.id.to_string());
                    }
                }
            }
        }
        let defaults = self.default_arrangement();
        for item in self.items {
            if !placed.insert(item.id) {
                continue;
            }
            if item.bottom {
                insert_after_predecessor(&mut out.bottom, &defaults.bottom, item.id);
            } else {
                insert_after_predecessor(&mut out.top, &defaults.top, item.id);
            }
        }
        let mut hidden = HashSet::new();
        for id in &saved.hidden {
            if let Some(item) = self.lookup(id) {
                if !item.required {
                    hidden.insert(item.id);
                }
            }
        }
        let mut seen_hidden = HashSet::new();
        for id in out.top.iter().chain(out.bottom.iter()) {
            if hidden.contains(id.as_str()) && seen_hidden.insert(id.clone()) {
                out.hidden.push(id.clone());
            }
        }
        out
    }

    pub fn is_default(&self, arrangement: &Arrangement) -> bool {
        let defaults = self.default_arrangement();
        arrangement.top == defaults.top
            && arrangement.bottom == defaults.bottom
            && arrangement.hidden.is_empty()
    }

    pub fn stored(&self, arrangement: Arrangement) -> Option<Arrangement> {
        if self.is_default(&arrangement) {
            None
        } else {
            Some(arrangement)
        }
    }

    pub fn apply(&self, current: &Arrangement, change: &Change) -> Result<Arrangement, String> {
        if change.moves.is_empty() && change.hide.is_empty() && change.show.is_empty() {
            return Err("nothing to change: give moves, hide or show".into());
        }
        let mut out = self.resolve(Some(current));
        for movement in &change.moves {
            out = self.move_item(&out, movement)?;
        }
        let mut hidden = out.hidden.clone();
        for name in &change.hide {
            let item = self.item(name)?;
            if item.required {
                return Err(format!("{} can't be hidden; it can only move", item.label));
            }
            hidden.push(item.id.to_string());
        }
        for name in &change.show {
            let item = self.item(name)?;
            hidden.retain(|id| id != item.id);
        }
        out.hidden = hidden;
        Ok(self.resolve(Some(&out)))
    }

    fn item(&self, name: &str) -> Result<&'static Item, String> {
        if let Some(item) = self.lookup(name) {
            return Ok(item);
        }
        let ids = self
            .items
            .iter()
            .map(|item| item.id)
            .collect::<Vec<_>>()
            .join(", ");
        Err(format!(
            "the {} has no item {:?}; its items are {}",
            self.name.to_lowercase(),
            name,
            ids
        ))
    }

    fn move_item(&self, current: &Arrangement, movement: &Move) -> Result<Arrangement, String> {
        let item = self.item(&movement.id)?;
        let mut position = movement.position.trim().to_lowercase();
        let mut group = movement.group.trim().to_lowercase();
        let mut anchor: Option<&'static str> = None;
        let mut relative = false;
        if let Some((kind, name)) = position.split_once(':') {
            if kind == "before" || kind == "after" {
                let kind = kind.to_string();
                let name = name.to_string();
                relative = true;
                let other = self.item(&name)?;
                if other.id == item.id {
                    return Err(format!("can't place {} relative to itself", item.label));
                }
                let anchor_group = if current.bottom.iter().any(|id| id == other.id) {
                    "bottom"
                } else {
                    "top"
                };
                if !group.is_empty() && group != anchor_group {
                    return Err(format!(
                        "{} is in the {} group, not {}",
                        other.label, anchor_group, group
                    ));
                }
                group = anchor_group.to_string();
                anchor = Some(other.id);
                position = kind;
            }
        }
        let mut slot: usize = 0;
        if !relative {
            handle_position(&mut position, &mut group, &mut slot, &movement.position)?;
        }
        match group.as_str() {
            "" => {
                group = if current.bottom.iter().any(|id| id == item.id) {
                    "bottom".into()
                } else {
                    "top".into()
                };
            }
            "top" => {}
            "bottom" => {
                if !self.has_bottom() {
                    return Err(format!(
                        "the {} has no bottom group",
                        self.name.to_lowercase()
                    ));
                }
            }
            _ => return Err(format!("group {:?} isn't top or bottom", movement.group)),
        }
        let mut out = Arrangement {
            top: current
                .top
                .iter()
                .filter(|id| id.as_str() != item.id)
                .cloned()
                .collect(),
            bottom: current
                .bottom
                .iter()
                .filter(|id| id.as_str() != item.id)
                .cloned()
                .collect(),
            hidden: current.hidden.clone(),
        };
        let target = if group == "bottom" {
            &mut out.bottom
        } else {
            &mut out.top
        };
        match position.as_str() {
            "first" => target.insert(0, item.id.to_string()),
            "last" => target.push(item.id.to_string()),
            "before" => {
                let at = anchor
                    .and_then(|anchor| target.iter().position(|id| id == anchor))
                    .unwrap_or(0);
                target.insert(at, item.id.to_string());
            }
            "after" => {
                let at = anchor
                    .and_then(|anchor| target.iter().position(|id| id == anchor))
                    .map(|at| at + 1)
                    .unwrap_or(target.len());
                target.insert(at, item.id.to_string());
            }
            "slot" => {
                let at = slot.min(target.len());
                target.insert(at, item.id.to_string());
            }
            _ => {}
        }
        Ok(out)
    }
}

fn invalid_position(original: &str) -> String {
    format!(
        "position {:?} isn't one of first, last, before:<id>, after:<id> or a slot number",
        original
    )
}

fn handle_position(
    position: &mut String,
    group: &mut String,
    slot: &mut usize,
    original: &str,
) -> Result<(), String> {
    if *position == "top" || *position == "start" {
        *position = "first".into();
        if group.is_empty() {
            *group = "top".into();
        }
    } else if position.is_empty() {
        *position = "first".into();
    } else if *position == "end" {
        *position = "last".into();
    } else if let Ok(number) = original.trim().parse::<i64>() {
        if number < 1 {
            return Err(format!("slot {number} doesn't exist; slots count from 1"));
        }
        *slot = (number - 1) as usize;
        *position = "slot".into();
        if group.is_empty() {
            *group = "top".into();
        }
    } else if *position != "first" && *position != "last" {
        return Err(invalid_position(original));
    }
    Ok(())
}

fn insert_after_predecessor(group: &mut Vec<String>, defaults: &[String], id: &str) {
    let at = defaults.iter().position(|item| item == id);
    if let Some(at) = at {
        for index in (0..at).rev() {
            if let Some(position) = group.iter().position(|item| item == &defaults[index]) {
                group.insert(position + 1, id.to_string());
                return;
            }
        }
    }
    group.insert(0, id.to_string());
}

pub fn same_arrangement(a: &Arrangement, b: &Arrangement) -> bool {
    let visible = |arrangement: &Arrangement, ids: &[String]| {
        ids.iter()
            .filter(|id| !arrangement.hidden.contains(id))
            .cloned()
            .collect::<Vec<_>>()
    };
    let mut a_hidden = a.hidden.clone();
    let mut b_hidden = b.hidden.clone();
    a_hidden.sort();
    b_hidden.sort();
    visible(a, &a.top) == visible(b, &b.top)
        && visible(a, &a.bottom) == visible(b, &b.bottom)
        && a_hidden == b_hidden
}

pub fn describe_order(area: &Area, arrangement: &Arrangement) -> String {
    let labels = |ids: &[String]| {
        ids.iter()
            .filter(|id| !arrangement.hidden.contains(id))
            .map(|id| area.label(id))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut text = format!("{} from the top: {}", area.name, labels(&arrangement.top));
    let bottom = labels(&arrangement.bottom);
    if !bottom.is_empty() {
        text.push_str("; pinned at the bottom: ");
        text.push_str(&bottom);
    }
    if !arrangement.hidden.is_empty() {
        let hidden = arrangement
            .hidden
            .iter()
            .map(|id| area.label(id))
            .collect::<Vec<_>>()
            .join(", ");
        text.push_str("; hidden: ");
        text.push_str(&hidden);
    }
    text.push('.');
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAVIGATION: &str =
        include_str!("../../../internal/modules/portal/internal/catalog/navigation.json");

    #[test]
    fn the_sidebar_items_are_the_ones_the_portal_is_checked_against() {
        let map: serde_json::Value = serde_json::from_str(NAVIGATION).unwrap();
        for name in AREAS {
            let expected: Vec<_> = map[name]["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|item| {
                    (
                        item["id"].as_str().unwrap(),
                        item["label"].as_str().unwrap(),
                    )
                })
                .collect();
            let known: Vec<_> = area(name)
                .unwrap()
                .items
                .iter()
                .map(|item| (item.id, item.label))
                .collect();
            assert_eq!(known, expected);
        }
    }

    #[test]
    fn an_arrangement_keeps_the_till_history_where_it_was_put() {
        let workspace = area(WORKSPACE).unwrap();
        let sent = Arrangement {
            top: vec!["tillHistory".into(), "dashboard".into()],
            hidden: vec!["groups".into()],
            ..Default::default()
        };
        let kept = workspace.resolve(Some(&sent));
        assert_eq!(kept.top[0], "tillHistory");
        assert_eq!(kept.hidden, ["groups"]);
    }
}
