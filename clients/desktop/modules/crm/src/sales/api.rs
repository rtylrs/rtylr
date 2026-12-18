//! `crm.sales.v1` client. Its specs are emitted as `<Service>.openapi.json`,
//! which the api crate's generator does not pick up, so the types and calls
//! are declared here from `voxie/gen/openapi/crm/sales/v1` and sent with
//! `Client::send_json`. Replace with the generated client once it exists.

use rtylr_api::{ApiError, Body, Client, Int64, Method};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

type Q = Vec<(&'static str, String)>;

fn opt(q: &mut Q, key: &'static str, value: &str) {
    if !value.trim().is_empty() {
        q.push((key, value.trim().to_string()));
    }
}

fn enc(id: &str) -> String {
    rtylr_api::wire::encode_path(&id)
}

/// Drops empty strings and nulls so optional fields stay absent (`compact`).
pub fn compact(value: Value) -> Value {
    match value {
        Value::Object(map) => Value::Object(
            map.into_iter()
                .filter(|(_, v)| !(v.is_null() || v.as_str().is_some_and(str::is_empty)))
                .map(|(k, v)| (k, compact(v)))
                .collect(),
        ),
        other => other,
    }
}

fn to_json<T: Serialize>(v: &T) -> Result<Value, ApiError> {
    serde_json::to_value(v)
        .map(compact)
        .map_err(|e| ApiError::Encode(e.to_string()))
}

macro_rules! wire {
    ($(#[$m:meta])* pub struct $name:ident { $($f:ident : $t:ty),* $(,)? }) => {
        $(#[$m])*
        #[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
        #[serde(default)]
        pub struct $name { $(pub $f: $t),* }
    };
}

wire!(
    pub struct Rep {
        id: String,
        name: String,
    }
);
wire!(
    pub struct ListRepsResponse {
        reps: Vec<Rep>,
    }
);

wire!(
    pub struct Lead {
        id: String,
        assigned_to: String,
        attempt_count: i32,
        billing: String,
        city: String,
        company_id: String,
        company_name: String,
        converted_at: String,
        country: String,
        created_at: String,
        customer_id: String,
        deal_id: String,
        disqualify_reason: String,
        email: String,
        first_name: String,
        import_batch_id: String,
        industry: String,
        job_title: String,
        last_activity_at: String,
        last_name: String,
        linkedin: String,
        next_follow_up: String,
        notes: String,
        phone: String,
        size: String,
        source: String,
        status: String,
        updated_at: String,
        value: String,
        website: String,
    }
);

wire!(
    pub struct LeadFields {
        assigned_to: String,
        billing: String,
        city: String,
        company_name: String,
        country: String,
        email: String,
        first_name: String,
        industry: String,
        job_title: String,
        last_name: String,
        linkedin: String,
        notes: String,
        phone: String,
        size: String,
        source: String,
        value: String,
        website: String,
    }
);

impl LeadFields {
    pub fn from_lead(l: &Lead) -> Self {
        Self {
            assigned_to: l.assigned_to.clone(),
            billing: l.billing.clone(),
            city: l.city.clone(),
            company_name: l.company_name.clone(),
            country: l.country.clone(),
            email: l.email.clone(),
            first_name: l.first_name.clone(),
            industry: l.industry.clone(),
            job_title: l.job_title.clone(),
            last_name: l.last_name.clone(),
            linkedin: l.linkedin.clone(),
            notes: l.notes.clone(),
            phone: l.phone.clone(),
            size: l.size.clone(),
            source: l.source.clone(),
            value: l.value.clone(),
            website: l.website.clone(),
        }
    }
}

wire!(
    pub struct ListLeadsResponse {
        leads: Vec<Lead>,
        next_cursor: String,
        total: Int64,
    }
);
wire!(
    pub struct LeadStatusCount {
        status: String,
        count: Int64,
    }
);
wire!(
    pub struct LeadStats {
        by_status: Vec<LeadStatusCount>,
        calls_today: Int64,
        connected_today: Int64,
        converted_this_month: Int64,
        follow_ups_overdue: Int64,
        follow_ups_today: Int64,
    }
);
wire!(
    pub struct LeadFacets {
        cities: Vec<String>,
        countries: Vec<String>,
        industries: Vec<String>,
        sizes: Vec<String>,
        sources: Vec<String>,
    }
);
wire!(
    pub struct LeadEnvelope {
        lead: Lead,
    }
);
wire!(
    pub struct ConvertLeadResponse {
        deal: Option<Deal>,
        lead: Lead,
    }
);

wire!(
    pub struct Activity {
        id: String,
        created_by: String,
        deal_id: String,
        duration_seconds: i32,
        lead_id: String,
        notes: String,
        occurred_at: String,
        outcome: String,
        r#type: String,
    }
);
wire!(
    pub struct ListActivitiesResponse {
        activities: Vec<Activity>,
        next_cursor: String,
    }
);

wire!(
    pub struct SalesTask {
        id: String,
        assigned_to: String,
        company_name: String,
        completed_at: String,
        created_at: String,
        deal_id: String,
        deal_title: String,
        due_date: String,
        lead_id: String,
        lead_name: String,
        phone: String,
        title: String,
        r#type: String,
    }
);
wire!(
    pub struct SalesTaskFields {
        assigned_to: String,
        deal_id: String,
        due_date: String,
        lead_id: String,
        title: String,
        r#type: String,
    }
);
wire!(
    pub struct ListTasksResponse {
        tasks: Vec<SalesTask>,
        next_cursor: String,
    }
);
wire!(
    pub struct TaskCounts {
        due_today: Int64,
        overdue: Int64,
        upcoming: Int64,
    }
);

wire!(
    pub struct LogActivity {
        deal_id: String,
        lead_id: String,
        duration_seconds: i32,
        notes: String,
        occurred_at: String,
        outcome: String,
        r#type: String,
        follow_up: Option<SalesTaskFields>,
    }
);

wire!(
    pub struct Stage {
        id: String,
        kind: String,
        name: String,
        pipeline_id: String,
        position: i32,
        probability: i32,
    }
);
wire!(
    pub struct StageFields {
        id: String,
        kind: String,
        name: String,
        probability: i32,
    }
);
wire!(
    pub struct Pipeline {
        id: String,
        is_default: bool,
        name: String,
        stages: Vec<Stage>,
    }
);
wire!(
    pub struct PipelineFields {
        name: String,
        stages: Vec<StageFields>,
    }
);
wire!(
    pub struct ListPipelinesResponse {
        pipelines: Vec<Pipeline>,
    }
);

wire!(
    pub struct Deal {
        id: String,
        amount: String,
        assigned_to: String,
        billing: String,
        closed_at: String,
        company_id: String,
        company_name: String,
        contact_name: String,
        created_at: String,
        customer_id: String,
        expected_close_date: String,
        last_activity_at: String,
        lead_id: String,
        lost_reason: String,
        next_follow_up: String,
        notes: String,
        pipeline_id: String,
        source: String,
        stage_changed_at: String,
        stage_id: String,
        status: String,
        title: String,
        value: String,
    }
);
wire!(
    pub struct DealFields {
        assigned_to: String,
        billing: String,
        company_name: String,
        contact_name: String,
        expected_close_date: String,
        notes: String,
        pipeline_id: String,
        source: String,
        stage_id: String,
        title: String,
        value: String,
    }
);

impl DealFields {
    pub fn from_deal(d: &Deal) -> Self {
        Self {
            assigned_to: d.assigned_to.clone(),
            billing: d.billing.clone(),
            company_name: d.company_name.clone(),
            contact_name: d.contact_name.clone(),
            expected_close_date: d.expected_close_date.clone(),
            notes: d.notes.clone(),
            pipeline_id: d.pipeline_id.clone(),
            source: d.source.clone(),
            stage_id: d.stage_id.clone(),
            title: d.title.clone(),
            value: d.value.clone(),
        }
    }
}

wire!(
    pub struct DealEnvelope {
        deal: Deal,
    }
);
wire!(
    pub struct GetDealResponse {
        deal: Deal,
        contract: Option<Contract>,
    }
);
wire!(
    pub struct WinDealResponse {
        deal: Deal,
        contract: Option<Contract>,
    }
);
wire!(
    pub struct ListDealsResponse {
        deals: Vec<Deal>,
        next_cursor: String,
        total: Int64,
    }
);
wire!(
    pub struct BoardColumn {
        stage: Stage,
        amount: String,
        deals: Int64,
        weighted_amount: String,
    }
);
wire!(
    pub struct DealBoard {
        columns: Vec<BoardColumn>,
        pipeline: Pipeline,
    }
);
wire!(
    pub struct DealStats {
        average_days_to_win: f64,
        average_won_amount: String,
        open_amount: String,
        open_deals: Int64,
        weighted_amount: String,
        win_rate: f64,
        won_amount_this_month: String,
        won_this_month: Int64,
    }
);
wire!(
    pub struct SalesActivityDay {
        date: String,
        calls: Int64,
        deals_won: Int64,
        leads_added: Int64,
        reached: Int64,
    }
);
wire!(
    pub struct RepActivity {
        rep_id: String,
        calls: Int64,
        deals_lost: Int64,
        deals_won: Int64,
        leads_qualified: Int64,
        reached: Int64,
        won_amount: String,
    }
);
wire!(
    pub struct SalesActivity {
        calls: Int64,
        days: Vec<SalesActivityDay>,
        deals_lost: Int64,
        deals_won: Int64,
        leads_added: Int64,
        leads_qualified: Int64,
        reached: Int64,
        reps: Vec<RepActivity>,
        won_amount: String,
    }
);

wire!(
    pub struct Contract {
        id: String,
        billing: String,
        created_at: String,
        customer_id: String,
        deal_id: String,
        end_date: String,
        lead_id: String,
        mrr: String,
        notes: String,
        plan: String,
        seats: i32,
        signed_at: String,
        signed_by_name: String,
        start_date: String,
        updated_at: String,
        value: String,
    }
);
wire!(
    pub struct ContractFields {
        billing: String,
        end_date: String,
        notes: String,
        plan: String,
        seats: i32,
        signed_at: String,
        signed_by_name: String,
        start_date: String,
        value: String,
    }
);
wire!(
    pub struct CreateContract {
        billing: String,
        customer_id: String,
        deal_id: String,
        end_date: String,
        notes: String,
        plan: String,
        seats: i32,
        signed_at: String,
        signed_by_name: String,
        start_date: String,
        value: String,
    }
);
wire!(
    pub struct ContractEnvelope {
        contract: Contract,
    }
);
wire!(
    pub struct ListContractsResponse {
        contracts: Vec<Contract>,
        limit: i32,
        offset: i32,
        total: Int64,
    }
);

wire!(
    pub struct LeadImport {
        id: String,
        completed_at: String,
        created: i32,
        created_at: String,
        created_by: String,
        failed: i32,
        file_name: String,
        skipped: i32,
        status: String,
        total_rows: i32,
        updated: i32,
    }
);
wire!(
    pub struct LeadImportEnvelope {
        import: LeadImport,
    }
);
wire!(
    pub struct ListLeadImportsResponse {
        imports: Vec<LeadImport>,
    }
);
wire!(
    pub struct ImportLeadRow {
        row: i32,
        lead: LeadFields,
    }
);
wire!(
    pub struct ImportLeadRowsBody {
        assigned_to: String,
        duplicates: String,
        rows: Vec<ImportLeadRow>,
        source: String,
    }
);
wire!(
    pub struct ImportLeadRowResult {
        row: i32,
        lead_id: String,
        outcome: String,
        error: String,
    }
);
wire!(
    pub struct ImportLeadRowsResponse {
        results: Vec<ImportLeadRowResult>,
    }
);
wire!(
    pub struct UndoImportResponse {
        kept: Int64,
        removed: Int64,
    }
);

/// Lead list/stats query parameters (`leadFilterParams`), already encoded.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LeadQuery {
    pub params: Vec<(&'static str, String)>,
}

pub struct Sales<'a>(pub &'a Client);

impl Sales<'_> {
    fn get<T: serde::de::DeserializeOwned>(
        &self,
        path: &str,
        q: &[(&'static str, String)],
    ) -> Result<T, ApiError> {
        self.0.send_json(Method::Get, path, q, Body::None)
    }

    fn send<T: serde::de::DeserializeOwned>(
        &self,
        m: Method,
        path: &str,
        body: Value,
    ) -> Result<T, ApiError> {
        self.0.send_json(m, path, &[], Body::Json(body))
    }

    // Team
    pub fn list_reps(&self) -> Result<Vec<Rep>, ApiError> {
        self.get::<ListRepsResponse>("/crm/sales/v1/reps", &[])
            .map(|r| r.reps)
    }

    // Leads
    pub fn list_leads(
        &self,
        q: &LeadQuery,
        statuses: &str,
        sort: &str,
        cursor: &str,
        limit: u32,
    ) -> Result<ListLeadsResponse, ApiError> {
        let mut params = q.params.clone();
        opt(&mut params, "statuses", statuses);
        opt(&mut params, "sort", sort);
        opt(&mut params, "cursor", cursor);
        params.push(("limit", limit.to_string()));
        self.get("/crm/sales/v1/leads", &params)
    }
    pub fn lead_stats(&self, q: &LeadQuery) -> Result<LeadStats, ApiError> {
        self.get("/crm/sales/v1/leads/stats", &q.params)
    }
    pub fn lead_facets(&self) -> Result<LeadFacets, ApiError> {
        self.get("/crm/sales/v1/leads/facets", &[])
    }
    pub fn get_lead(&self, id: &str) -> Result<Lead, ApiError> {
        self.get::<LeadEnvelope>(&format!("/crm/sales/v1/leads/{}", enc(id)), &[])
            .map(|r| r.lead)
    }
    pub fn create_lead(&self, lead: &LeadFields) -> Result<Lead, ApiError> {
        self.send::<LeadEnvelope>(
            Method::Post,
            "/crm/sales/v1/leads",
            json!({ "lead": to_json(lead)? }),
        )
        .map(|r| r.lead)
    }
    pub fn update_lead(
        &self,
        id: &str,
        lead: &LeadFields,
        status: &str,
        disqualify_reason: &str,
    ) -> Result<Lead, ApiError> {
        let body = compact(
            json!({ "lead": to_json(lead)?, "status": status, "disqualify_reason": disqualify_reason }),
        );
        self.send::<LeadEnvelope>(
            Method::Put,
            &format!("/crm/sales/v1/leads/{}", enc(id)),
            body,
        )
        .map(|r| r.lead)
    }
    pub fn delete_lead(&self, id: &str) -> Result<Value, ApiError> {
        self.0.send_json(
            Method::Delete,
            &format!("/crm/sales/v1/leads/{}", enc(id)),
            &[],
            Body::None,
        )
    }
    /// Bulk assign / status change (`updateLeads`).
    pub fn update_leads(
        &self,
        ids: &[String],
        assign_to: &str,
        unassign: bool,
        status: &str,
        disqualify_reason: &str,
    ) -> Result<Value, ApiError> {
        let mut body = compact(
            json!({ "ids": ids, "assign_to": assign_to, "status": status, "disqualify_reason": disqualify_reason }),
        );
        if unassign {
            body["unassign"] = json!(true);
        }
        self.send(Method::Put, "/crm/sales/v1/leads", body)
    }
    pub fn delete_leads(&self, ids: &[String]) -> Result<Value, ApiError> {
        self.send(
            Method::Post,
            "/crm/sales/v1/leads/delete",
            json!({ "ids": ids }),
        )
    }
    pub fn convert_lead(
        &self,
        id: &str,
        create_deal: bool,
        deal: Option<&DealFields>,
    ) -> Result<ConvertLeadResponse, ApiError> {
        let mut body = json!({ "create_deal": create_deal });
        if let Some(d) = deal {
            body["deal"] = to_json(d)?;
        }
        self.send(
            Method::Put,
            &format!("/crm/sales/v1/leads/{}/conversion", enc(id)),
            body,
        )
    }

    // Activities and tasks
    pub fn lead_activities(
        &self,
        lead_id: &str,
        cursor: &str,
    ) -> Result<ListActivitiesResponse, ApiError> {
        let mut q = vec![("limit", "30".to_string())];
        opt(&mut q, "cursor", cursor);
        self.get(
            &format!("/crm/sales/v1/leads/{}/activities", enc(lead_id)),
            &q,
        )
    }
    pub fn deal_activities(
        &self,
        deal_id: &str,
        cursor: &str,
    ) -> Result<ListActivitiesResponse, ApiError> {
        let mut q = vec![("limit", "30".to_string())];
        opt(&mut q, "cursor", cursor);
        self.get(
            &format!("/crm/sales/v1/deals/{}/activities", enc(deal_id)),
            &q,
        )
    }
    pub fn log_activity(&self, a: &LogActivity) -> Result<Value, ApiError> {
        self.send(Method::Post, "/crm/sales/v1/activities", to_json(a)?)
    }
    pub fn delete_activity(&self, id: &str) -> Result<Value, ApiError> {
        self.0.send_json(
            Method::Delete,
            &format!("/crm/sales/v1/activities/{}", enc(id)),
            &[],
            Body::None,
        )
    }
    #[allow(clippy::too_many_arguments)]
    pub fn list_tasks(
        &self,
        scope: &str,
        assigned_to: &str,
        due: &str,
        lead_id: &str,
        deal_id: &str,
        cursor: &str,
        limit: u32,
        today: &str,
    ) -> Result<ListTasksResponse, ApiError> {
        let mut q = Q::new();
        opt(&mut q, "scope", scope);
        opt(&mut q, "assigned_to", assigned_to);
        opt(&mut q, "due", due);
        opt(&mut q, "lead_id", lead_id);
        opt(&mut q, "deal_id", deal_id);
        opt(&mut q, "cursor", cursor);
        q.push(("limit", limit.to_string()));
        opt(&mut q, "today", today);
        self.get("/crm/sales/v1/tasks", &q)
    }
    pub fn task_counts(&self, assigned_to: &str, today: &str) -> Result<TaskCounts, ApiError> {
        let mut q = Q::new();
        opt(&mut q, "assigned_to", assigned_to);
        opt(&mut q, "today", today);
        self.get("/crm/sales/v1/tasks/counts", &q)
    }
    pub fn create_task(&self, task: &SalesTaskFields) -> Result<Value, ApiError> {
        self.send(
            Method::Post,
            "/crm/sales/v1/tasks",
            json!({ "task": to_json(task)? }),
        )
    }
    pub fn complete_task(&self, id: &str, done: bool) -> Result<Value, ApiError> {
        self.send(
            Method::Put,
            &format!("/crm/sales/v1/tasks/{}/completion", enc(id)),
            json!({ "done": done }),
        )
    }
    pub fn delete_task(&self, id: &str) -> Result<Value, ApiError> {
        self.0.send_json(
            Method::Delete,
            &format!("/crm/sales/v1/tasks/{}", enc(id)),
            &[],
            Body::None,
        )
    }

    // Pipelines and deals
    pub fn list_pipelines(&self) -> Result<Vec<Pipeline>, ApiError> {
        self.get::<ListPipelinesResponse>("/crm/sales/v1/pipelines", &[])
            .map(|r| r.pipelines)
    }
    pub fn save_pipeline(&self, id: Option<&str>, p: &PipelineFields) -> Result<Value, ApiError> {
        match id {
            Some(id) => self.send(
                Method::Put,
                &format!("/crm/sales/v1/pipelines/{}", enc(id)),
                to_json(p)?,
            ),
            None => self.send(
                Method::Post,
                "/crm/sales/v1/pipelines",
                json!({ "pipeline": to_json(p)? }),
            ),
        }
    }
    pub fn delete_pipeline(&self, id: &str) -> Result<Value, ApiError> {
        self.0.send_json(
            Method::Delete,
            &format!("/crm/sales/v1/pipelines/{}", enc(id)),
            &[],
            Body::None,
        )
    }
    pub fn deal_board(
        &self,
        pipeline_id: &str,
        assigned_to: &str,
        search: &str,
    ) -> Result<DealBoard, ApiError> {
        let mut q = Q::new();
        opt(&mut q, "pipeline_id", pipeline_id);
        opt(&mut q, "assigned_to", assigned_to);
        opt(&mut q, "search", search);
        self.get("/crm/sales/v1/deals/board", &q)
    }
    pub fn stage_deals(
        &self,
        stage_id: &str,
        assigned_to: &str,
        search: &str,
        cursor: &str,
        limit: u32,
    ) -> Result<ListDealsResponse, ApiError> {
        let mut q = Q::new();
        opt(&mut q, "assigned_to", assigned_to);
        opt(&mut q, "search", search);
        opt(&mut q, "cursor", cursor);
        q.push(("limit", limit.to_string()));
        self.get(&format!("/crm/sales/v1/stages/{}/deals", enc(stage_id)), &q)
    }
    pub fn deal_stats(
        &self,
        pipeline_id: &str,
        assigned_to: &str,
        today: &str,
        utc_offset: i32,
    ) -> Result<DealStats, ApiError> {
        let mut q = Q::new();
        opt(&mut q, "pipeline_id", pipeline_id);
        opt(&mut q, "assigned_to", assigned_to);
        opt(&mut q, "today", today);
        q.push(("utc_offset_minutes", utc_offset.to_string()));
        self.get("/crm/sales/v1/deals/stats", &q)
    }
    pub fn sales_activity(
        &self,
        days: u32,
        assigned_to: &str,
        today: &str,
        utc_offset: i32,
    ) -> Result<SalesActivity, ApiError> {
        let mut q = vec![("days", days.to_string())];
        opt(&mut q, "assigned_to", assigned_to);
        opt(&mut q, "today", today);
        q.push(("utc_offset_minutes", utc_offset.to_string()));
        self.get("/crm/sales/v1/activity", &q)
    }
    #[allow(clippy::too_many_arguments)]
    pub fn list_deals(
        &self,
        pipeline_id: &str,
        statuses: &str,
        assigned_to: &str,
        search: &str,
        sort: &str,
        cursor: &str,
        limit: u32,
    ) -> Result<ListDealsResponse, ApiError> {
        let mut q = Q::new();
        opt(&mut q, "pipeline_id", pipeline_id);
        opt(&mut q, "statuses", statuses);
        opt(&mut q, "assigned_to", assigned_to);
        opt(&mut q, "search", search);
        opt(&mut q, "sort", sort);
        opt(&mut q, "cursor", cursor);
        q.push(("limit", limit.to_string()));
        self.get("/crm/sales/v1/deals", &q)
    }
    pub fn get_deal(&self, id: &str) -> Result<GetDealResponse, ApiError> {
        self.get(&format!("/crm/sales/v1/deals/{}", enc(id)), &[])
    }
    pub fn create_deal(&self, d: &DealFields) -> Result<Deal, ApiError> {
        self.send::<DealEnvelope>(
            Method::Post,
            "/crm/sales/v1/deals",
            json!({ "deal": to_json(d)? }),
        )
        .map(|r| r.deal)
    }
    pub fn update_deal(&self, id: &str, d: &DealFields) -> Result<Deal, ApiError> {
        self.send::<DealEnvelope>(
            Method::Put,
            &format!("/crm/sales/v1/deals/{}", enc(id)),
            to_json(d)?,
        )
        .map(|r| r.deal)
    }
    pub fn move_deal(&self, id: &str, stage_id: &str) -> Result<Deal, ApiError> {
        self.send::<DealEnvelope>(
            Method::Put,
            &format!("/crm/sales/v1/deals/{}/stage", enc(id)),
            json!({ "stage_id": stage_id }),
        )
        .map(|r| r.deal)
    }
    pub fn win_deal(
        &self,
        id: &str,
        contract: Option<&ContractFields>,
    ) -> Result<WinDealResponse, ApiError> {
        let body = match contract {
            Some(c) => json!({ "contract": to_json(c)? }),
            None => json!({}),
        };
        self.send(
            Method::Put,
            &format!("/crm/sales/v1/deals/{}/win", enc(id)),
            body,
        )
    }
    pub fn lose_deal(&self, id: &str, reason: &str) -> Result<Deal, ApiError> {
        self.send::<DealEnvelope>(
            Method::Put,
            &format!("/crm/sales/v1/deals/{}/lose", enc(id)),
            json!({ "reason": reason }),
        )
        .map(|r| r.deal)
    }
    pub fn reopen_deal(&self, id: &str, stage_id: &str) -> Result<Deal, ApiError> {
        let body = compact(json!({ "stage_id": stage_id }));
        self.send::<DealEnvelope>(
            Method::Put,
            &format!("/crm/sales/v1/deals/{}/reopen", enc(id)),
            body,
        )
        .map(|r| r.deal)
    }
    pub fn delete_deal(&self, id: &str) -> Result<Value, ApiError> {
        self.0.send_json(
            Method::Delete,
            &format!("/crm/sales/v1/deals/{}", enc(id)),
            &[],
            Body::None,
        )
    }

    // Imports
    pub fn list_imports(&self) -> Result<Vec<LeadImport>, ApiError> {
        self.get::<ListLeadImportsResponse>("/crm/sales/v1/lead-imports", &[])
            .map(|r| r.imports)
    }
    pub fn start_import(&self, file_name: &str, total_rows: i32) -> Result<LeadImport, ApiError> {
        self.send::<LeadImportEnvelope>(
            Method::Post,
            "/crm/sales/v1/lead-imports",
            json!({ "file_name": file_name, "total_rows": total_rows }),
        )
        .map(|r| r.import)
    }
    pub fn import_rows(
        &self,
        id: &str,
        body: &ImportLeadRowsBody,
    ) -> Result<ImportLeadRowsResponse, ApiError> {
        self.send(
            Method::Post,
            &format!("/crm/sales/v1/lead-imports/{}/rows", enc(id)),
            to_json(body)?,
        )
    }
    pub fn finish_import(&self, id: &str) -> Result<LeadImport, ApiError> {
        self.send::<LeadImportEnvelope>(
            Method::Put,
            &format!("/crm/sales/v1/lead-imports/{}", enc(id)),
            json!({}),
        )
        .map(|r| r.import)
    }
    pub fn undo_import(&self, id: &str) -> Result<UndoImportResponse, ApiError> {
        self.0.send_json(
            Method::Delete,
            &format!("/crm/sales/v1/lead-imports/{}", enc(id)),
            &[],
            Body::None,
        )
    }

    // Contracts
    pub fn list_contracts(
        &self,
        signed: Option<bool>,
        limit: u32,
        offset: u32,
    ) -> Result<ListContractsResponse, ApiError> {
        let mut q = vec![("limit", limit.to_string()), ("offset", offset.to_string())];
        if let Some(s) = signed {
            q.push(("signed", s.to_string()));
        }
        self.get("/crm/sales/v1/contracts", &q)
    }
    pub fn create_contract(&self, c: &CreateContract) -> Result<Contract, ApiError> {
        self.send::<ContractEnvelope>(Method::Post, "/crm/sales/v1/contracts", to_json(c)?)
            .map(|r| r.contract)
    }
    pub fn update_contract(&self, id: &str, c: &ContractFields) -> Result<Contract, ApiError> {
        self.send::<ContractEnvelope>(
            Method::Put,
            &format!("/crm/sales/v1/contracts/{}", enc(id)),
            to_json(c)?,
        )
        .map(|r| r.contract)
    }
}

#[cfg(test)]
mod tests {
    use super::{compact, Lead, ListLeadsResponse};
    use serde_json::json;

    #[test]
    fn compact_drops_empty_optional_fields() {
        let v = compact(json!({"a": "", "b": "x", "c": null, "d": {"e": ""}}));
        assert_eq!(v, json!({"b": "x", "d": {}}));
    }

    #[test]
    fn leads_decode_with_missing_and_string_int_fields() {
        let r: ListLeadsResponse = serde_json::from_value(
            json!({"leads": [{"id": "7", "attempt_count": 2}], "total": "1"}),
        )
        .unwrap();
        assert_eq!(r.total.0, 1);
        assert_eq!(
            r.leads[0],
            Lead {
                id: "7".into(),
                attempt_count: 2,
                ..Default::default()
            }
        );
    }
}
