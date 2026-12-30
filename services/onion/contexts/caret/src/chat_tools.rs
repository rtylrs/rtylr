//! The reads Caret can run during a chat. Each one is a GET on this API, sent
//! through the full router with the person's own credentials, so sign-in, plan,
//! role and business checks are the same ones the pages go through.

use std::net::SocketAddr;
use std::sync::OnceLock;
use std::time::Duration;

use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{header, HeaderMap, Method, Request, StatusCode};
use axum::Router;
use serde_json::{json, Map, Value};
use tower::ServiceExt;

pub(crate) mod cash;

const READ_TIMEOUT: Duration = Duration::from_secs(15);
const MAX_READ_BYTES: usize = 4 << 20;
const MAX_MODEL_OUTPUT_BYTES: usize = 24_000;

pub struct Param {
    name: &'static str,
    kind: &'static str,
    description: &'static str,
    choices: &'static [&'static str],
    required: bool,
}

pub struct ReadTool {
    pub name: &'static str,
    description: &'static str,
    path: &'static str,
    params: &'static [Param],
}

const fn text(name: &'static str, description: &'static str) -> Param {
    Param {
        name,
        kind: "string",
        description,
        choices: &[],
        required: false,
    }
}

const fn number(name: &'static str, description: &'static str) -> Param {
    Param {
        name,
        kind: "integer",
        description,
        choices: &[],
        required: false,
    }
}

const RANGE: Param = text(
    "period",
    "First and last day as YYYY-MM-DD,YYYY-MM-DD. Leave out for the last 30 days.",
);
const REPORT_PERIOD: Param = Param {
    name: "period",
    kind: "string",
    description: "Length of the report.",
    choices: &["month", "quarter", "year"],
    required: true,
};
const LIMIT: Param = number("limit", "Rows to return, at most 50.");
const OFFSET: Param = number("offset", "Rows to skip.");
const PAGE: Param = number("page", "Page number, from 1.");
const PAGE_SIZE: Param = number("page_size", "Rows per page, at most 50.");
const DATE_FROM: Param = text("date_from", "First day, YYYY-MM-DD.");
const DATE_TO: Param = text("date_to", "Last day, YYYY-MM-DD.");

pub const READ_TOOLS: &[ReadTool] = &[
    cash::TOOL,
    ReadTool {
        name: "insights.get_revenue_series",
        description: "Total revenue and revenue per day for a date range.",
        path: "/insights/revenue/v1/overview",
        params: &[RANGE],
    },
    ReadTool {
        name: "insights.get_revenue_comparison",
        description: "Revenue for a date range compared with an earlier one.",
        path: "/insights/revenue/v1/comparison",
        params: &[
            RANGE,
            Param {
                name: "compare_to",
                kind: "string",
                description: "What to compare with.",
                choices: &["previous_period", "same_period_last_year"],
                required: true,
            },
        ],
    },
    ReadTool {
        name: "insights.get_revenue_by_app",
        description: "Revenue split by where it was sold, such as POS, store or invoices.",
        path: "/insights/revenue/v1/by-app",
        params: &[RANGE],
    },
    ReadTool {
        name: "insights.list_bestsellers",
        description: "Best-selling products.",
        path: "/insights/product/v1/best-sellers",
        params: &[LIMIT],
    },
    ReadTool {
        name: "insights.list_slow_movers",
        description: "Products that have barely sold.",
        path: "/insights/product/v1/slow-movers",
        params: &[number("days", "How many days back to look.")],
    },
    ReadTool {
        name: "insights.get_sales_by_category",
        description: "Sales by product category.",
        path: "/insights/product/v1/categories",
        params: &[],
    },
    ReadTool {
        name: "insights.get_margin_distribution",
        description: "Product margins.",
        path: "/insights/product/v1/margins",
        params: &[],
    },
    ReadTool {
        name: "insights.list_top_customers",
        description: "Customers who spent the most.",
        path: "/insights/customer/v1/top",
        params: &[RANGE, PAGE, LIMIT],
    },
    ReadTool {
        name: "erp.list_products",
        description: "Search or list inventory products with price and stock.",
        path: "/erp/product/v1/products",
        params: &[
            text("search", "Name, SKU or barcode to look for."),
            LIMIT,
            OFFSET,
        ],
    },
    ReadTool {
        name: "erp.list_reorder_suggestions",
        description: "Products that should be reordered.",
        path: "/erp/product/v1/reorder-suggestions",
        params: &[LIMIT, OFFSET],
    },
    ReadTool {
        name: "pos.list_low_stock_items",
        description: "Products that are low or out of stock.",
        path: "/erp/inventory/v1/low-stock",
        params: &[LIMIT, OFFSET],
    },
    ReadTool {
        name: "pos.list_orders",
        description: "Point-of-sale orders.",
        path: "/pos/orders/v1/orders",
        params: &[
            text("status", "Order status."),
            DATE_FROM,
            DATE_TO,
            text("search", "Order number or customer."),
            PAGE,
            PAGE_SIZE,
        ],
    },
    ReadTool {
        name: "pos.get_day_summary",
        description: "Point-of-sale totals for one day.",
        path: "/pos/day-summary/v1/day-summary",
        params: &[Param {
            name: "date",
            kind: "string",
            description: "The day, YYYY-MM-DD.",
            choices: &[],
            required: true,
        }],
    },
    ReadTool {
        name: "store.list_orders",
        description: "Online store orders.",
        path: "/store/orders",
        params: &[],
    },
    ReadTool {
        name: "store.list_products",
        description: "Products listed in the online store.",
        path: "/store/products",
        params: &[],
    },
    ReadTool {
        name: "crm.list_customers",
        description: "Search or list customers.",
        path: "/crm/customer/v1/customers",
        params: &[
            text("search", "Name, email or phone to look for."),
            text("tier", "Loyalty tier."),
            text("tag", "Customer tag."),
            PAGE,
            PAGE_SIZE,
        ],
    },
    ReadTool {
        name: "finance.list_invoices",
        description: "Customer invoices.",
        path: "/finance/invoices/v1/invoices",
        params: &[
            Param {
                name: "status",
                kind: "string",
                description: "Invoice status. overdue: past the due date with money left. \
                              sent includes late ones, but not partly paid ones.",
                choices: &[
                    "draft",
                    "sent",
                    "viewed",
                    "partial",
                    "paid",
                    "overdue",
                    "cancelled",
                    "void",
                ],
                required: false,
            },
            text("search", "Invoice number or customer."),
            DATE_FROM,
            DATE_TO,
            PAGE,
            PAGE_SIZE,
        ],
    },
    ReadTool {
        name: "finance.list_expenses",
        description: "Recorded expenses.",
        path: "/finance/expenses/v1/expenses",
        params: &[PAGE, PAGE_SIZE],
    },
    ReadTool {
        name: "finance.get_pl_report",
        description: "Profit and loss for a month, quarter or year.",
        path: "/finance/report/v1/pl",
        params: &[
            REPORT_PERIOD,
            Param {
                name: "date",
                kind: "string",
                description: "Any day inside the period, YYYY-MM-DD.",
                choices: &[],
                required: true,
            },
        ],
    },
    ReadTool {
        name: "finance.get_cash_flow_report",
        description: "Cash in and out for the current month, quarter or year.",
        path: "/finance/statement/v1/cash-flow",
        params: &[REPORT_PERIOD],
    },
];

// Providers only accept letters, digits, underscores and dashes in names.
pub fn wire_name(name: &str) -> String {
    name.replace('.', "__")
}

pub fn by_wire_name(name: &str) -> Option<&'static ReadTool> {
    READ_TOOLS.iter().find(|tool| wire_name(tool.name) == name)
}

impl ReadTool {
    pub fn definition(&self) -> Value {
        let properties: Map<String, Value> = self
            .params
            .iter()
            .map(|param| {
                let mut schema = json!({"type": param.kind, "description": param.description});
                if !param.choices.is_empty() {
                    schema["enum"] = json!(param.choices);
                }
                (param.name.to_string(), schema)
            })
            .collect();
        let required: Vec<&str> = self
            .params
            .iter()
            .filter(|param| param.required)
            .map(|param| param.name)
            .collect();
        json!({"type": "function", "function": {
            "name": wire_name(self.name),
            "description": self.description,
            "parameters": {"type": "object", "properties": properties, "required": required},
        }})
    }

    /// Builds the request path from declared parameters only, so the model can
    /// never add a query of its own.
    pub fn uri(&self, input: &Map<String, Value>) -> Result<String, String> {
        if self.name == cash::TOOL.name {
            return cash::uri(input);
        }
        let mut query = Vec::new();
        for param in self.params {
            let value = match input.get(param.name) {
                None | Some(Value::Null) => String::new(),
                Some(Value::String(value)) => value.trim().to_string(),
                Some(Value::Number(value)) => value.to_string(),
                Some(_) => return Err(format!("{} has the wrong type", param.name)),
            };
            if value.is_empty() {
                if param.required {
                    return Err(format!("{} is required", param.name));
                }
                continue;
            }
            if !param.choices.is_empty() && !param.choices.contains(&value.as_str()) {
                return Err(format!(
                    "{} must be one of: {}",
                    param.name,
                    param.choices.join(", ")
                ));
            }
            let value = if param.kind == "integer" {
                let parsed: i64 = value
                    .parse()
                    .map_err(|_| format!("{} must be a whole number", param.name))?;
                let max = if matches!(param.name, "limit" | "page_size") {
                    50
                } else {
                    100_000
                };
                parsed.clamp(0, max).to_string()
            } else {
                value
            };
            query.push(format!("{}={}", param.name, encode(&value)));
        }
        if query.is_empty() {
            return Ok(self.path.to_string());
        }
        Ok(format!("{}?{}", self.path, query.join("&")))
    }
}

fn encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// The person asking: what their browser sent, replayed on every read.
#[derive(Clone)]
pub struct Caller {
    headers: HeaderMap,
    address: Option<SocketAddr>,
}

impl Caller {
    pub fn new(headers: &HeaderMap, address: Option<SocketAddr>) -> Self {
        let mut headers = headers.clone();
        for name in [
            header::ACCEPT,
            header::ACCEPT_ENCODING,
            header::CONNECTION,
            header::CONTENT_LENGTH,
            header::CONTENT_TYPE,
            header::EXPECT,
            header::IF_NONE_MATCH,
            header::IF_MODIFIED_SINCE,
            header::RANGE,
            header::TRANSFER_ENCODING,
            header::UPGRADE,
        ] {
            headers.remove(name);
        }
        headers.remove("idempotency-key");
        Self { headers, address }
    }
}

/// The finished API router, filled in once at startup.
#[derive(Default)]
pub struct ApiGateway(OnceLock<Router>);

impl ApiGateway {
    pub fn connect(&self, router: Router) {
        let _ = self.0.set(router);
    }

    pub async fn read(&self, caller: &Caller, uri: &str) -> Result<Value, String> {
        const FAILED: &str = "This information could not be loaded.";
        let router = self.0.get().cloned().ok_or(FAILED)?;
        let mut request = Request::builder()
            .method(Method::GET)
            .uri(uri)
            .body(Body::empty())
            .map_err(|_| FAILED)?;
        *request.headers_mut() = caller.headers.clone();
        if let Some(address) = caller.address {
            request.extensions_mut().insert(ConnectInfo(address));
        }
        let read = async {
            let response = router.oneshot(request).await.map_err(|_| FAILED)?;
            let status = response.status();
            let bytes = axum::body::to_bytes(response.into_body(), MAX_READ_BYTES)
                .await
                .map_err(|_| "The result is too large. Ask for fewer rows or a shorter period.")?;
            Ok::<_, &str>((status, bytes))
        };
        let (status, bytes) = tokio::time::timeout(READ_TIMEOUT, read)
            .await
            .map_err(|_| "This took too long to load.")??;
        let body: Option<Value> = serde_json::from_slice(&bytes).ok();
        match status {
            status if status.is_success() => body.ok_or_else(|| FAILED.into()),
            StatusCode::UNAUTHORIZED => Err("The person needs to sign in again.".into()),
            StatusCode::FORBIDDEN => {
                Err("The person does not have permission to see this information.".into())
            }
            status if status.is_client_error() => Err(body
                .as_ref()
                .and_then(|body| body.get("message"))
                .and_then(Value::as_str)
                .unwrap_or(FAILED)
                .to_string()),
            _ => Err(FAILED.into()),
        }
    }
}

pub fn clip(value: &str, max: usize) -> &str {
    if value.len() <= max {
        return value;
    }
    let mut end = max;
    while !value.is_char_boundary(end) {
        end -= 1;
    }
    &value[..end]
}

/// What the model sees of a result. A cut result says so, or the model would
/// present part of a list as all of it.
pub fn for_model(result: &Result<Value, String>) -> String {
    match result {
        Err(error) => json!({ "error": error }).to_string(),
        Ok(output) => {
            let full = output.to_string();
            if full.len() <= MAX_MODEL_OUTPUT_BYTES {
                return full;
            }
            json!({
                "incomplete": true,
                "note": "Only the start of the result is shown. Do not total or count it.",
                "start": clip(&full, MAX_MODEL_OUTPUT_BYTES),
            })
            .to_string()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::tool_by_name;
    use axum::routing::get;

    fn input(value: Value) -> Map<String, Value> {
        value.as_object().cloned().unwrap()
    }

    #[test]
    fn every_tool_is_a_registered_read() {
        for tool in READ_TOOLS {
            let registered = tool_by_name(tool.name).expect(tool.name);
            assert_eq!(registered.scope, "read", "{}", tool.name);
            assert_eq!(by_wire_name(&wire_name(tool.name)).unwrap().name, tool.name);
        }
    }

    #[test]
    fn only_declared_and_escaped_parameters_reach_the_url() {
        let tool = by_wire_name("erp__list_products").unwrap();
        let uri = tool
            .uri(&input(
                json!({"search": "tea&business_id=9 #x", "limit": 9000, "business_id": 9}),
            ))
            .unwrap();
        assert_eq!(
            uri,
            "/erp/product/v1/products?search=tea%26business_id%3D9%20%23x&limit=50"
        );
    }

    #[test]
    fn required_and_fixed_choices_are_checked() {
        let tool = by_wire_name("insights__get_revenue_comparison").unwrap();
        assert!(tool.uri(&Map::new()).unwrap_err().contains("required"));
        assert!(tool
            .uri(&input(json!({"compare_to": "last decade"})))
            .unwrap_err()
            .contains("must be one of"));
        assert!(tool
            .uri(&input(json!({"compare_to": "previous_period"})))
            .is_ok());
        let invoices = by_wire_name("finance__list_invoices").unwrap();
        assert_eq!(
            invoices.uri(&input(json!({"status": "overdue"}))).unwrap(),
            "/finance/invoices/v1/invoices?status=overdue"
        );
        assert!(invoices.uri(&input(json!({"status": "late"}))).is_err());
    }

    #[tokio::test]
    async fn reads_carry_the_callers_credentials_and_refusals_come_back() {
        let gateway = ApiGateway::default();
        gateway.connect(Router::new().route(
            "/mine",
            get(|headers: HeaderMap| async move {
                match headers.get("authorization").and_then(|v| v.to_str().ok()) {
                    Some("Bearer owner") => Ok(axum::Json(json!({"ok": true}))),
                    _ => Err(StatusCode::FORBIDDEN),
                }
            }),
        ));
        let caller = |token: &str| {
            let mut headers = HeaderMap::new();
            headers.insert("authorization", token.parse().unwrap());
            headers.insert("content-length", "99".parse().unwrap());
            Caller::new(&headers, None)
        };
        assert_eq!(
            gateway.read(&caller("Bearer owner"), "/mine").await,
            Ok(json!({"ok": true}))
        );
        let refused = gateway.read(&caller("Bearer cashier"), "/mine").await;
        assert!(refused.unwrap_err().contains("permission"));
    }

    #[test]
    fn a_cut_result_says_it_is_incomplete() {
        let shown = for_model(&Ok(json!("é".repeat(MAX_MODEL_OUTPUT_BYTES))));
        assert!(shown.contains("\"incomplete\":true"));
    }
}
