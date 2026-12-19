use super::*;
use onion_erp_stock_transfers::{
    domain::{StockAction, StockChange},
    infrastructure::pos::{record, StockError},
};
use voxie_contracts::contracts::pos::stock::v1::types::{
    AdjustStockRequest, AdjustStockResponse, ReceiveStockRequest, ReceiveStockResponse,
    TransferStockRequest, TransferStockResponse, WasteStockRequest, WasteStockResponse,
};

async fn change(
    s: &Register,
    u: &AuthUser,
    input: StockChange,
    fallback: &'static str,
) -> Result<i64, Response> {
    if !u.has_app_permission(APP_POS, "pos:employees:manage") {
        return Err(ApiError::permission_denied().into_response());
    }
    let b = business(s, u).await?;
    let id = record(&s.catalog.0, b, input).await.map_err(|e| {
        match e {
            StockError::Missing => ApiError::not_found("Inventory product was not found"),
            StockError::Insufficient => ApiError::new(
                StatusCode::CONFLICT,
                "Insufficient stock for this operation",
            ),
            StockError::Storage => ApiError::internal(fallback),
        }
        .into_response()
    })?;
    s.orders
        .backplane
        .invalidate(&[format!("cache:product:{b}:*"), format!("cache:menu:{b}:*")])
        .await;
    Ok(id)
}
macro_rules! action {
    ($handler:ident,$req:ty,$res:ident,$kind:ident,$message:literal,$fallback:literal) => {
        pub(super) async fn $handler(
            State(s): State<Arc<Register>>,
            Extension(u): Extension<AuthUser>,
            req: Request,
        ) -> Result<Response, Response> {
            let r: $req = contract_body(req).await?;
            let mut checks = ContractChecks::default();
            checks.required_positive("branch_id", r.branch_id);
            checks.required_positive("product_id", r.product_id);
            checks.required_positive_amount("quantity", r.quantity);
            if StockAction::$kind != StockAction::Adjust {
                checks.required("note", &r.note)
            }
            checks.required_positive("employee_id", r.employee_id);
            checks.finish()?;
            let input = StockChange {
                action: StockAction::$kind,
                branch: r.branch_id.unwrap_or_default(),
                product: r.product_id.unwrap_or_default(),
                quantity: r.quantity.unwrap_or_default(),
                note: r.note,
                employee: r.employee_id.unwrap_or_default(),
            };
            let movement_id = change(&s, &u, input, $fallback).await?;
            Ok(json_response(
                StatusCode::OK,
                &$res {
                    movement_id,
                    message: $message.into(),
                },
            ))
        }
    };
}
action!(
    receive,
    ReceiveStockRequest,
    ReceiveStockResponse,
    Receive,
    "Stock received successfully",
    "Failed to receive stock"
);
action!(
    adjust,
    AdjustStockRequest,
    AdjustStockResponse,
    Adjust,
    "Stock adjusted successfully",
    "Failed to adjust stock"
);
action!(
    waste,
    WasteStockRequest,
    WasteStockResponse,
    Waste,
    "Waste recorded successfully",
    "Failed to record waste"
);
pub(super) async fn transfer(
    State(s): State<Arc<Register>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let r: TransferStockRequest = contract_body(req).await?;
    let mut checks = ContractChecks::default();
    checks.required_positive("from_branch_id", r.from_branch_id);
    checks.required_positive("to_branch_id", r.to_branch_id);
    checks.required_positive("product_id", r.product_id);
    checks.required_positive_amount("quantity", r.quantity);
    checks.required("note", &r.note);
    checks.required_positive("employee_id", r.employee_id);
    checks.finish()?;
    let input = StockChange {
        action: StockAction::Transfer(r.to_branch_id.unwrap_or_default()),
        branch: r.from_branch_id.unwrap_or_default(),
        product: r.product_id.unwrap_or_default(),
        quantity: r.quantity.unwrap_or_default(),
        note: r.note,
        employee: r.employee_id.unwrap_or_default(),
    };
    let movement_id = change(&s, &u, input, "Failed to transfer stock").await?;
    Ok(json_response(
        StatusCode::OK,
        &TransferStockResponse {
            movement_id,
            message: "Stock transferred successfully".into(),
        },
    ))
}
use onion_platform::authorization::APP_POS;
use voxie_contracts::contracts::pos::stock::v1::types::{
    ListInventoryResponse, ListStockMovementsResponse, LowStockResponse,
};

async fn reports(s: &Register, u: &AuthUser) -> Result<i64, Response> {
    if !u.has_app_permission(APP_POS, "pos:reports:view") {
        return Err(ApiError::permission_denied().into_response());
    }
    business(s, u).await
}
pub(super) async fn movements(
    State(s): State<Arc<Register>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let branch = parse_query_i64(raw.as_deref(), "branch_id")?;
    let product = parse_query_i64(raw.as_deref(), "product_id")?;
    let b = reports(&s, &u).await?;
    if branch == 0 || product == 0 {
        return Err(ApiError::bad_request("branch_id and product_id are required").into_response());
    }
    let movements = s
        .catalog
        .movements(b, branch, product)
        .await
        .map_err(|_| ApiError::internal("Failed to list stock movements").into_response())?;
    Ok(json_response(
        StatusCode::OK,
        &ListStockMovementsResponse { movements },
    ))
}
pub(super) async fn inventory(
    State(s): State<Arc<Register>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let branch = parse_query_i64(raw.as_deref(), "branch_id")?;
    let b = reports(&s, &u).await?;
    if branch == 0 {
        return Err(ApiError::bad_request("branch_id is required").into_response());
    }
    let inventory = s
        .catalog
        .inventory(b, branch, false)
        .await
        .map_err(|_| ApiError::internal("Failed to list inventory").into_response())?;
    Ok(json_response(
        StatusCode::OK,
        &ListInventoryResponse { inventory },
    ))
}
pub(super) async fn low(
    State(s): State<Arc<Register>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let branch = parse_query_i64(raw.as_deref(), "branch_id")?;
    let mut checks = ContractChecks::default();
    checks.required_positive(
        "branch_id",
        first_query_value(raw.as_deref(), "branch_id").map(|_| branch),
    );
    checks.finish()?;
    let b = reports(&s, &u).await?;
    let items = s
        .catalog
        .inventory(b, branch, true)
        .await
        .map_err(|_| ApiError::internal("Failed to list low stock items").into_response())?;
    Ok(json_response(StatusCode::OK, &LowStockResponse { items }))
}
