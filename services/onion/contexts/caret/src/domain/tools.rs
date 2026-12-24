use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

use super::registry_data::CORE_TOOL_DEFS;

const MAX_TOOL_INPUT_BYTES: usize = 12 * 1024;
const MAX_TOOL_INPUT_KEYS: usize = 32;
const MAX_TOOL_STRING_VALUE_LEN: usize = 4000;
const MAX_PENDING_TOOL_APPROVALS: usize = 512;
const PENDING_TOOL_APPROVAL_TTL: Duration = Duration::from_secs(5 * 60);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaretMode {
    Ask,
    Agent,
    Analyst,
    Support,
}

impl CaretMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Ask => "ask",
            Self::Agent => "agent",
            Self::Analyst => "analyst",
            Self::Support => "support",
        }
    }
}

pub fn parse_mode(raw: &str) -> CaretMode {
    match raw.trim().to_lowercase().as_str() {
        "agent" => CaretMode::Agent,
        "analyst" => CaretMode::Analyst,
        "support" => CaretMode::Support,
        _ => CaretMode::Ask,
    }
}

#[derive(Debug, Clone)]
pub struct ToolDef {
    pub name: &'static str,
    pub description: &'static str,
    pub module: &'static str,
    pub scope: &'static str,
    pub requires_approval: bool,
    pub input_hint: &'static str,
    pub output_hint: &'static str,
    pub freshness: &'static str,
    pub side_effect: &'static str,
    pub approval_reason: &'static str,
    pub personal: bool,
}

impl Default for ToolDef {
    fn default() -> Self {
        Self {
            name: "",
            description: "",
            module: "",
            scope: "",
            requires_approval: false,
            input_hint: "",
            output_hint: "",
            freshness: "",
            side_effect: "",
            approval_reason: "",
            personal: false,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ToolProposal {
    pub action: String,
    pub prompt: String,
}

fn trim_is_empty(value: &str) -> bool {
    value.trim().is_empty()
}

struct ToolContract {
    input: &'static str,
    output: &'static str,
    freshness: &'static str,
    side_effect: &'static str,
    approval_reason: &'static str,
}

pub fn enrich_tool_definition(mut tool: ToolDef) -> ToolDef {
    let contract = contract_for_tool(&tool);
    if trim_is_empty(tool.input_hint) {
        tool.input_hint = contract.input;
    }
    if trim_is_empty(tool.output_hint) {
        tool.output_hint = contract.output;
    }
    if trim_is_empty(tool.freshness) {
        tool.freshness = contract.freshness;
    }
    if trim_is_empty(tool.side_effect) {
        tool.side_effect = contract.side_effect;
    }
    if trim_is_empty(tool.approval_reason) {
        tool.approval_reason = contract.approval_reason;
    }
    tool
}

fn contract_for_tool(tool: &ToolDef) -> ToolContract {
    if tool.scope == "write" {
        return ToolContract {
            input: write_input_hint(tool),
            output: "A confirmation object with the created or changed record and a stable operation identifier.",
            freshness: "live; execute only after explicit approval",
            side_effect: "writes business data or sends a business-side effect",
            approval_reason: "This action can change business data or communicate externally.",
        };
    }
    match tool.name {
        "business.snapshot" => ToolContract {
            input: r#"{"question":"what the owner wants to understand"}"#,
            output: "A tenant-scoped evidence bundle with metric labels, rows, query specs, and freshness metadata.",
            freshness: "live at request time",
            side_effect: "read-only; no business data is changed",
            approval_reason: "",
        },
        "business.get_kpis" => ToolContract {
            input: r#"{"period":"today|week|month"}"#,
            output: "Headline tenant-scoped KPI values with the period used for each value.",
            freshness: "live at request time",
            side_effect: "read-only; no business data is changed",
            approval_reason: "",
        },
        "analytics.query" => ToolContract {
            input: r#"{"question":"the user's business analytics question"}"#,
            output: "Rows and a count from the authenticated tenant's allowlisted analytics view.",
            freshness: "live at request time",
            side_effect: "read-only; no business data is changed",
            approval_reason: "",
        },
        "documents.map_form_fields" => ToolContract {
            input: r#"{"document":"text containing Label: value lines","fields":[{"id":"optional","label":"Phone number","role":"Edit|Checkbox|Button","value":"optional current value"}],"form":"optional form name","threshold":0.5,"allow_submit":false} (limits: 8 KB document, 32 fields, 64 values, 1200 field-value pairs; threshold defaults to 0.5 when omitted or 0)"#,
            output: "A per-field plan with the chosen action (fill, check, click, or skip), the value to use, a probability, and a needs_review flag; fields are ordered for application (fills, then checks, then any approved submit click). It maps values that already exist in the supplied document and never invents data; plan values may contain the document's personal data and are returned only to the requesting user.",
            freshness: "computed from the supplied document and field list at request time",
            side_effect: "read-only; no business data is changed",
            approval_reason: "",
        },
        "erp.list_reorder_suggestions" => ToolContract {
            input: "{}",
            output: "Products at or below their configured reorder point, with current stock, reorder point, suggested quantity, and confidence.",
            freshness: "live at request time",
            side_effect: "read-only; no business data is changed",
            approval_reason: "",
        },
        "web.search" => ToolContract {
            input: "",
            output: "Up to eight public results, each with title, URL, snippet and, for news, a publish date. Raw material to answer from, not an answer.",
            freshness: "live web",
            side_effect: "read-only; sends the query to a public search engine",
            approval_reason: "",
        },
        "tools.search" => ToolContract {
            input: "",
            output: "Up to eight matching tools with their exact call contract; call one next.",
            freshness: "the tool catalog",
            side_effect: "read-only",
            approval_reason: "",
        },
        "utilities.calculate" => ToolContract {
            input: "",
            output: "The exact result of the expression.",
            freshness: "computed",
            side_effect: "read-only",
            approval_reason: "",
        },
        "utilities.time" => ToolContract {
            input: "",
            output: "The timezone, local time and date.",
            freshness: "live clock",
            side_effect: "read-only",
            approval_reason: "",
        },
        "account.profile" => ToolContract {
            input: "",
            output: "The signed-in person's name, role and current business.",
            freshness: "live",
            side_effect: "read-only",
            approval_reason: "",
        },
        "memory.remember" => ToolContract {
            input: r#"{"key":"stable preference name","value":"fact or preference to remember"}"#,
            output: "A confirmation of the saved memory and its normalized key.",
            freshness: "persistent after approval",
            side_effect: "persists user-approved memory used in future conversations",
            approval_reason: "This changes what Caret will remember about the business or user.",
        },
        _ => ToolContract {
            input: generic_input_hint(tool),
            output: "A tenant-scoped result matching the tool description; empty results are reported as empty, not inferred.",
            freshness: "live at request time",
            side_effect: "read-only; no business data is changed",
            approval_reason: "",
        },
    }
}

fn generic_input_hint(tool: &ToolDef) -> &'static str {
    let name = tool.name.to_lowercase();
    let description = tool.description.to_lowercase();
    if name.contains(".get_") && description.contains(" by id") {
        return r#"{"id":"record id from a list or search tool"}"#;
    }
    if description.contains("date range") || description.contains("over a period") {
        return r#"{"start_date":"YYYY-MM-DD","end_date":"YYYY-MM-DD"}"#;
    }
    if name.contains(".get_") {
        return "{}";
    }
    if name.contains(".list_") {
        return r#"{"limit":number,"offset":number,"search":"optional filter","status":"optional filter"}"#;
    }
    if name.contains("report") || name.contains("series") || name.contains("comparison") {
        return r#"{"start_date":"YYYY-MM-DD","end_date":"YYYY-MM-DD","timezone":"IANA timezone"}"#;
    }
    r#"{"filters":{...},"limit":number}"#
}

fn write_input_hint(tool: &ToolDef) -> &'static str {
    let name = tool.name.to_lowercase();
    match name.as_str() {
        "crm.create_customer" => {
            r#"{"first_name":"optional","last_name":"optional","name":"optional full name","email":"optional","phone":"optional","notes":"optional"}"#
        }
        "flow.create_task" => {
            r#"{"title":"required task title","project_id":"optional project id number, from flow.get_roadmap, never a name; leave it out for My tasks","description":"optional","due_date":"YYYY-MM-DD","priority":"none|low|medium|high|urgent","assignee_id":"optional user id number, or me; leave it out when the person did not say who"}"#
        }
        "finance.create_invoice" => {
            r#"{"customer_id":"customer id","items":[{"description":"text","quantity":number,"unit_price":number}],"due_date":"YYYY-MM-DD"}"#
        }
        "finance.record_expense" => {
            r#"{"amount":number,"category_id":"category id","description":"reason","expense_date":"YYYY-MM-DD"}"#
        }
        "erp.create_product" => {
            r#"{"name":"required","sale_price":number,"cost_price":number,"stock_quantity":number,"sku":"optional","barcode":"optional","description":"optional","image_url":"optional","category_id":"optional id","supplier_id":"optional id","brand_id":"optional id","low_stock_threshold":number,"reorder_quantity":number}"#
        }
        "erp.update_product" => {
            r#"{"product_id":"required id","name":"optional","sale_price":number,"cost_price":number,"stock_quantity":number,"sku":"optional","barcode":"optional","low_stock_threshold":number,"reorder_quantity":number,"is_active":true}"#
        }
        "erp.delete_product" => r#"{"product_id":"required id"}"#,
        "erp.set_stock" => {
            r#"{"product_id":"product id","quantity":number,"reason":"inventory adjustment reason"}"#
        }
        _ if name.contains("remember") => {
            r#"{"key":"stable preference name","value":"fact or preference to remember"}"#
        }
        _ if name.contains("schedule") => {
            r#"{"template_id":"report template","cadence":"daily|weekly|monthly","channel":"delivery channel","recipient":"destination"}"#
        }
        _ if name.contains("refund") => {
            r#"{"order_id":"order id","amount":number,"reason":"business reason"}"#
        }
        _ if name.contains("create") || name.contains("record") || name.contains("set_") => {
            r#"{"fields":{...required fields from the target module}}"#
        }
        _ => r#"{"id":"target record id","reason":"why this action is needed","fields":{...}}"#,
    }
}

pub fn tool_by_name(name: &str) -> Option<ToolDef> {
    let name = name.trim();
    CORE_TOOL_DEFS
        .iter()
        .find(|tool| tool.name == name)
        .cloned()
        .map(enrich_tool_definition)
}

pub fn tool_allowed_for_mode(mode: CaretMode, tool: &ToolDef) -> bool {
    if mode == CaretMode::Support {
        return false;
    }
    match mode {
        CaretMode::Agent => true,
        CaretMode::Ask | CaretMode::Analyst => tool.scope == "read",
        CaretMode::Support => false,
    }
}

pub fn tools_for_mode(mode: CaretMode) -> Vec<ToolDef> {
    CORE_TOOL_DEFS
        .iter()
        .filter(|tool| tool_allowed_for_mode(mode, tool))
        .cloned()
        .map(enrich_tool_definition)
        .collect()
}

fn canonical_tool_field_name(key: &str) -> String {
    let key = key.trim();
    let mut camel = String::with_capacity(key.len() + 4);
    let chars: Vec<char> = key.chars().collect();
    for (index, character) in chars.iter().enumerate() {
        if index > 0
            && character.is_ascii_uppercase()
            && (chars[index - 1].is_ascii_lowercase() || chars[index - 1].is_ascii_digit())
        {
            camel.push('_');
        }
        camel.push(*character);
    }
    let mapped: String = camel
        .chars()
        .map(|character| {
            if character.is_alphabetic()
                || character.is_numeric()
                || character == '_'
                || character == '-'
            {
                character.to_lowercase().next().unwrap_or(character)
            } else {
                '_'
            }
        })
        .collect();
    mapped.replace('-', "_").trim_matches('_').to_string()
}

fn normalize_tool_value(value: &Value) -> Value {
    match value {
        Value::Object(object) => Value::Object(
            object
                .iter()
                .map(|(key, value)| (canonical_tool_field_name(key), normalize_tool_value(value)))
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.iter().map(normalize_tool_value).collect()),
        other => other.clone(),
    }
}

fn own_wrapper_field(tool_name: &str) -> &'static str {
    match tool_name {
        "documents.map_form_fields" => "fields",
        "utilities.statistics" => "data",
        _ => "",
    }
}

fn unwrap_tool_input(out: &mut Map<String, Value>, own_field: &str) -> bool {
    let mut unwrapped = false;
    for wrapper in ["input", "fields", "data", "payload", "record"] {
        if wrapper == own_field {
            continue;
        }
        let nested = match out.get(wrapper) {
            Some(Value::Object(object)) => object.clone(),
            _ => continue,
        };
        out.remove(wrapper);
        for (key, value) in nested {
            if !out.contains_key(&key) {
                out.insert(key, value);
            }
        }
        unwrapped = true;
    }
    unwrapped
}

pub fn normalize_tool_input(name: &str, input: &Map<String, Value>) -> Map<String, Value> {
    if input.is_empty() {
        return Map::new();
    }
    let mut out = Map::new();
    for (key, value) in input {
        let canonical = canonical_tool_field_name(key);
        if !out.contains_key(&canonical) {
            out.insert(canonical, normalize_tool_value(value));
        }
    }
    if let Some(tool) = tool_by_name(name) {
        let own_field = own_wrapper_field(tool.name);
        while unwrap_tool_input(&mut out, own_field) {}
    }
    out
}

fn validate_tool_value(value: &Value, depth: usize) -> Result<(), String> {
    if depth > 5 {
        return Err("nested input is too deep".into());
    }
    match value {
        Value::String(text) => {
            if text.len() > MAX_TOOL_STRING_VALUE_LEN {
                return Err("string value is too long".into());
            }
        }
        Value::Object(object) => {
            if object.len() > MAX_TOOL_INPUT_KEYS {
                return Err("nested object contains too many fields".into());
            }
            for (key, nested) in object {
                if key.trim().is_empty() {
                    return Err("nested object contains an empty field name".into());
                }
                validate_tool_value(nested, depth + 1)?;
            }
        }
        Value::Array(items) => {
            if items.len() > MAX_TOOL_INPUT_KEYS {
                return Err("array contains too many values".into());
            }
            for nested in items {
                validate_tool_value(nested, depth + 1)?;
            }
        }
        _ => {}
    }
    Ok(())
}

pub fn validate_tool_invocation(
    mode: CaretMode,
    tool: &ToolDef,
    input: &Map<String, Value>,
) -> Result<(), String> {
    let input = normalize_tool_input(tool.name, input);
    if !tool_allowed_for_mode(mode, tool) {
        return Err(format!(
            "tool {:?} is not available in {} mode",
            tool.name,
            mode.as_str()
        ));
    }
    if input.len() > MAX_TOOL_INPUT_KEYS {
        return Err("tool input contains too many fields".into());
    }
    let encoded = serde_json::to_vec(&Value::Object(input.clone()))
        .map_err(|error| format!("tool input is not valid JSON: {error}"))?;
    if encoded.len() > MAX_TOOL_INPUT_BYTES {
        return Err("tool input is too large".into());
    }
    for (key, value) in &input {
        if key.trim().is_empty() {
            return Err("tool input contains an empty field name".into());
        }
        if let Err(error) = validate_tool_value(value, 0) {
            return Err(format!("tool input {key:?}: {error}"));
        }
    }
    Ok(())
}

pub fn tool_call_fingerprint(name: &str, input: &Map<String, Value>) -> String {
    #[derive(Serialize)]
    struct Payload<'a> {
        name: &'a str,
        #[serde(skip_serializing_if = "Option::is_none")]
        input: Option<&'a Map<String, Value>>,
    }
    let payload = Payload {
        name: name.trim(),
        input: (!input.is_empty()).then_some(input),
    };
    let mut bytes = onion_platform::json::encode_go_json(&payload).unwrap_or_default();
    if bytes.last() == Some(&b'\n') {
        bytes.pop();
    }
    let digest = Sha256::digest(&bytes);
    digest
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<Vec<_>>()
        .join("")
}

#[derive(Debug, Clone)]
struct PendingToolApproval {
    proposal: ToolProposal,
    name: String,
    input_fingerprint: String,
    mode: CaretMode,
    business_id: i64,
    user_id: i64,
    expires_at: Instant,
}

pub mod pending_tool_approvals {
    use super::*;

    static ITEMS: LazyLock<Mutex<HashMap<String, PendingToolApproval>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));

    pub fn register(
        business_id: i64,
        user_id: i64,
        id: &str,
        tool: &ToolDef,
        input: &Map<String, Value>,
        mode: CaretMode,
        proposal: ToolProposal,
    ) -> Result<(), String> {
        let id = id.trim();
        if id.is_empty() {
            return Err(
                "tool approval is missing, expired, already used, or does not match the proposed call"
                    .into(),
            );
        }
        let now = Instant::now();
        let mut items = ITEMS.lock().unwrap_or_else(|error| error.into_inner());
        items.retain(|_, item| now <= item.expires_at);
        if items.len() >= MAX_PENDING_TOOL_APPROVALS {
            return Err(
                "tool approval is missing, expired, already used, or does not match the proposed call"
                    .into(),
            );
        }
        items.insert(
            id.to_string(),
            PendingToolApproval {
                proposal,
                name: tool.name.to_string(),
                input_fingerprint: tool_call_fingerprint(tool.name, input),
                mode,
                business_id,
                user_id,
                expires_at: now + PENDING_TOOL_APPROVAL_TTL,
            },
        );
        Ok(())
    }

    pub fn consume(
        business_id: i64,
        user_id: i64,
        id: &str,
        tool: &ToolDef,
        input: &Map<String, Value>,
        mode: Option<CaretMode>,
    ) -> Result<ToolProposal, String> {
        let id = id.trim();
        let now = Instant::now();
        let mut items = ITEMS.lock().unwrap_or_else(|error| error.into_inner());
        let Some(item) = items.get(id).cloned() else {
            return Err(
                "tool approval is missing, expired, already used, or does not match the proposed call"
                    .into(),
            );
        };
        if now > item.expires_at {
            items.remove(id);
            return Err(
                "tool approval is missing, expired, already used, or does not match the proposed call"
                    .into(),
            );
        }
        if item.name != tool.name
            || item.input_fingerprint != tool_call_fingerprint(tool.name, input)
            || mode.is_some_and(|mode| item.mode != mode)
        {
            return Err(
                "tool approval is missing, expired, already used, or does not match the proposed call"
                    .into(),
            );
        }
        if user_id != item.user_id || (item.business_id > 0 && business_id != item.business_id) {
            return Err(
                "tool approval is missing, expired, already used, or does not match the proposed call"
                    .into(),
            );
        }
        items.remove(id);
        Ok(item.proposal)
    }
}

pub mod active_replies {
    use super::*;

    #[derive(Default)]
    struct Active {
        next_id: u64,
        items: HashMap<String, (u64, Box<dyn FnOnce() + Send>)>,
    }

    static ITEMS: LazyLock<Mutex<Active>> = LazyLock::new(|| Mutex::new(Active::default()));

    fn key(user_id: i64, session_id: &str) -> String {
        format!("{user_id}:{session_id}")
    }

    pub fn start(
        user_id: i64,
        session_id: &str,
        cancel: Box<dyn FnOnce() + Send>,
    ) -> impl FnOnce() + Send + 'static {
        let mut active = ITEMS.lock().unwrap_or_else(|error| error.into_inner());
        active.next_id += 1;
        let id = active.next_id;
        let registry_key = key(user_id, session_id);
        active.items.insert(registry_key.clone(), (id, cancel));
        move || {
            let mut active = ITEMS.lock().unwrap_or_else(|error| error.into_inner());
            if active
                .items
                .get(&registry_key)
                .is_some_and(|(current, _)| *current == id)
            {
                active.items.remove(&registry_key);
            }
        }
    }

    pub fn stop(user_id: i64, session_id: &str) -> bool {
        let registry_key = key(user_id, session_id);
        let cancel = {
            let mut active = ITEMS.lock().unwrap_or_else(|error| error.into_inner());
            active.items.remove(&registry_key).map(|(_, cancel)| cancel)
        };
        match cancel {
            Some(cancel) => {
                cancel();
                true
            }
            None => false,
        }
    }
}

pub fn ai_provider_status() -> (bool, String, Map<String, Value>) {
    let opencode = std::env::var("OPENCODE_API_KEY")
        .unwrap_or_default()
        .trim()
        .to_string();
    let gemini = std::env::var("GEMINI_API_KEY").unwrap_or_default();
    let deepseek = std::env::var("DEEPSEEK_API_KEY").unwrap_or_default();
    let openai = std::env::var("OPENAI_API_KEY").unwrap_or_default();
    let mut providers: Vec<&'static str> = Vec::new();
    if !opencode.is_empty() {
        providers.push("opencode");
    }
    if !gemini.is_empty() {
        providers.push("gemini");
    }
    if !deepseek.is_empty() {
        providers.push("deepseek");
    }
    if !openai.is_empty() {
        providers.push("openai");
    }
    let preferred = std::env::var("AI_PRIMARY_PROVIDER").unwrap_or_default();
    if !preferred.is_empty() {
        if let Some(index) = providers.iter().position(|name| *name == preferred) {
            let selected = providers.remove(index);
            providers.insert(0, selected);
        }
    }
    let available = !providers.is_empty();
    let primary = providers.first().copied().unwrap_or_default().to_string();
    let statuses: Map<String, Value> = providers
        .into_iter()
        .map(|name| (name.to_string(), Value::Bool(true)))
        .collect();
    (available, primary, statuses)
}

pub fn friendly_tool_action(tool: &ToolDef) -> String {
    let action = match tool.name {
        "memory.remember" => "remember this for future Caret conversations".to_string(),
        "crm.create_customer" => "create a customer".into(),
        "pos.refund_order" => "refund an order".into(),
        "erp.set_stock" => "set product stock".into(),
        "erp.create_product" => "add an inventory product".into(),
        "erp.update_product" => "update an inventory product".into(),
        "erp.delete_product" => "delete an inventory product".into(),
        "erp.create_category" => "create an inventory category".into(),
        "erp.create_brand" => "create an inventory brand".into(),
        "erp.create_supplier" => "create a supplier".into(),
        "erp.create_warehouse" => "create a warehouse".into(),
        "erp.create_purchase_order" => "create a purchase order".into(),
        "erp.approve_purchase_order" => "approve a purchase order".into(),
        "erp.receive_purchase_order" => "receive a purchase order into inventory".into(),
        "erp.create_stock_transfer" => "create a stock transfer".into(),
        "erp.receive_stock_transfer" => "receive a stock transfer".into(),
        "hr.create_employee" => "create an employee record".into(),
        "flow.create_task" => "create a task".into(),
        "finance.record_expense" => "record an expense".into(),
        "finance.record_bill" => "record a supplier bill".into(),
        "finance.create_quote" => "create a customer quote".into(),
        "finance.create_invoice" => "create a customer invoice".into(),
        "finance.record_payment" => "record a customer payment".into(),
        "finance.send_invoice" => "send an invoice".into(),
        "booking.create_appointment" => "create a booking appointment".into(),
        "insights.schedule_report" => "schedule a recurring business insight".into(),
        _ => {
            let description = tool.description.trim().trim_end_matches('.');
            if description.is_empty() {
                tool.name.replace('.', " ")
            } else {
                let mut chars = description.chars();
                match chars.next() {
                    Some(first) => first.to_lowercase().collect::<String>() + chars.as_str(),
                    None => String::new(),
                }
            }
        }
    };
    action
}

pub fn tool_proposal(tool: &ToolDef, _input: &Map<String, Value>, described: &str) -> ToolProposal {
    if (tool.scope != "write" || tool.personal) && !tool.requires_approval {
        return ToolProposal::default();
    }
    let action = if described.trim().is_empty() {
        friendly_tool_action(tool)
    } else {
        described
            .trim()
            .chars()
            .take(MAX_TOOL_STRING_VALUE_LEN)
            .collect()
    };
    ToolProposal {
        prompt: format!("I am about to {action}. Confirm before I make any changes."),
        action,
    }
}
