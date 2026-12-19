use super::*;
#[cfg(test)]
#[test]
fn segment_rules_reject_invalid_filters_before_they_can_match_everyone() {
    use serde_json::json;
    assert!(rules(&json!({})).is_err());
    assert!(rules(&json!({"rules":[]})).is_err());
    assert!(rules(&json!({"rules":{"rules":[]}})).is_ok());
    assert!(rules(&json!({"rules":{"rules":["points >= 100","city = Lyon"]}})).is_ok());
    for invalid in ["  ", "points >= many", "city > 10", "unknown = 1"] {
        assert!(rules(&json!({"rules":{"rules":["points >= 100",invalid]}})).is_err());
    }
}
use onion_platform::http::{contract_body, parse_query_i32, parse_query_i64};
use voxie_contracts::contracts::crm::customer::v1::types::Customer;

fn bad(message: &str) -> Response {
    onekit_error_response(StatusCode::BAD_REQUEST, message)
}
fn failure(e: SegmentError, message: &str) -> Response {
    match e {
        SegmentError::NotFound => onekit_error_response(StatusCode::NOT_FOUND, "Segment not found"),
        _ => onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, message),
    }
}
fn customer(mut item: SegmentCustomer) -> Customer {
    let consent = std::mem::take(&mut item.consent);
    Customer {
        consent,
        ..customer_payload(item)
    }
}
fn id(raw: Option<&str>, key: &str) -> Result<i64, Response> {
    let id = parse_query_i32(raw, key)?;
    if id == 0 {
        return Err(bad("Segment ID is required"));
    }
    Ok(i64::from(id))
}
pub async fn list(
    State(s): State<Arc<SegmentsService>>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    #[derive(Serialize)]
    struct List {
        segments: Vec<Segment>,
    }
    let (b, _) = resolve_identity(&s, &u).await?;
    let segments = s
        .list(b)
        .await
        .map_err(|e| failure(e, "Failed to list segments"))?
        .into_iter()
        .map(segment_payload)
        .collect();
    Ok(json_response(StatusCode::OK, &List { segments }))
}
pub async fn detail(
    State(s): State<Arc<SegmentsService>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    #[derive(Serialize)]
    struct Detail {
        segment: Segment,
        customers: Vec<Customer>,
    }
    let id = id(q.as_deref(), "id")?;
    let (b, _) = resolve_identity(&s, &u).await?;
    let segment = segment_payload(
        s.get(b, id)
            .await
            .map_err(|e| failure(e, "Failed to get segment detail"))?,
    );
    let customers = match s.get_customers(b, id, 1, 50).await {
        Ok((items, _)) => items.into_iter().map(customer).collect(),
        Err(_) => {
            eprintln!("crm: failed to load segment detail customers");
            Vec::new()
        }
    };
    Ok(json_response(
        StatusCode::OK,
        &Detail { segment, customers },
    ))
}
pub async fn customers(
    State(s): State<Arc<SegmentsService>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    #[derive(Serialize)]
    struct Page {
        customers: Vec<Customer>,
        total: i64,
        page: i64,
        page_size: i64,
    }
    let q = raw.as_deref();
    let id = id(q, "segment_id")?;
    let page = parse_query_i64(q, "page")?.max(1);
    let size = parse_query_i64(q, "page_size")?;
    let page_size = if size < 1 { 20 } else { size.min(100) };
    if page - 1 > i64::from(i32::MAX) / page_size {
        return Err(bad("page offset is too large"));
    }
    let (b, _) = resolve_identity(&s, &u).await?;
    let (items, total) = s
        .get_customers(b, id, page, page_size)
        .await
        .map_err(|e| failure(e, "Failed to get segment customers"))?;
    Ok(json_response(
        StatusCode::OK,
        &Page {
            customers: items.into_iter().map(customer).collect(),
            total,
            page,
            page_size,
        },
    ))
}
pub async fn remove(
    State(s): State<Arc<SegmentsService>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let id = id(q.as_deref(), "id")?;
    if !u.has_app_permission(APP_CRM, "crm:customers:edit") {
        return Err(permission_denied());
    }
    let (b, _) = resolve_identity(&s, &u).await?;
    s.delete(b, id)
        .await
        .map_err(|e| failure(e, "Failed to delete segment"))?;
    Ok(json_response(
        StatusCode::OK,
        &DeleteSegmentResponse {
            message: "Segment deleted successfully".into(),
        },
    ))
}
fn rules(value: &serde_json::Value) -> Result<Vec<u8>, &'static str> {
    let doc = value.get("rules").ok_or("Segment rules are required")?;
    let invalid = "Segment rules must be a JSON array";
    let items = doc.get("rules").and_then(|v| v.as_array()).ok_or(invalid)?;
    for item in items {
        let rule = item.as_str().ok_or(invalid)?;
        if rule.trim().is_empty() {
            return Err("Segment rules contain an empty rule");
        }
        if !crate::infrastructure::supports_rule(rule) {
            return Err("Segment rules contain an unsupported rule");
        }
    }
    serde_json::to_vec(doc).map_err(|_| "Segment rules are invalid")
}
pub async fn save<const UPDATE: bool>(
    State(s): State<Arc<SegmentsService>>,
    Extension(u): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    #[derive(Default, serde::Deserialize)]
    #[serde(default)]
    struct Fields {
        id: i64,
        name: String,
        description: String,
    }
    let raw: serde_json::Value = contract_body(request).await?;
    let Fields {
        id,
        name,
        description,
    } = serde_json::from_value(raw.clone()).map_err(|_| bad("invalid request body"))?;
    if UPDATE && id == 0 {
        return Err(bad("Segment ID is required"));
    }
    if name.is_empty() {
        return Err(bad("Segment name is required"));
    }
    let filters = rules(&raw).map_err(bad)?;
    let (business_id, owner_id) = resolve_identity(&s, &u).await?;
    if UPDATE {
        s.update(&SegmentUpdateInput {
            id,
            business_id,
            owner_id,
            name,
            description,
            filters,
        })
        .await
        .map_err(|e| failure(e, "Failed to update segment"))?;
        return Ok(json_response(
            StatusCode::OK,
            &UpdateSegmentResponse {
                message: "Segment updated successfully".into(),
            },
        ));
    }
    #[derive(Serialize)]
    struct Created {
        segment_id: i64,
        message: &'static str,
    }
    let segment_id = s
        .create(&SegmentInput {
            business_id,
            owner_id,
            name,
            description,
            filters,
        })
        .await
        .map_err(|e| failure(e, "Failed to create segment"))?;
    Ok(json_response(
        StatusCode::OK,
        &Created {
            segment_id,
            message: "Segment created successfully",
        },
    ))
}
