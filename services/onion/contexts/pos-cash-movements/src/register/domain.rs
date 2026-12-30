use super::{CashMovement, CurrencyAmount, Input};
use chrono::{DateTime, NaiveDate, Utc};
use onion_pos_orders::{application::resume::Actor, domain::cash::Quotes};
#[derive(Debug)]
pub enum Failure {
    Duplicate,
    Missing(&'static str),
    Invalid,
    Currency,
    Precision,
    Expense,
    OwnDrawer,
    Storage,
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn customer_methods_keep_the_recorder_separate_from_the_employee() {
        let create = |kind: &str, method: &str, customer_id: Option<i64>, amount| {
            draft(
                Input {
                    client_entry_id: Some("offline-1".into()),
                    branch_id: Some(5),
                    session_id: Some(9),
                    r#type: Some(kind.into()),
                    customer_id,
                    payment_method: Some(method.into()),
                    ..Default::default()
                },
                1,
                2,
                Actor {
                    employee: 3,
                    roster: Some(7),
                },
                CurrencyAmount(amount),
                None,
            )
        };
        let card = create("customer_payment", "card", Some(4), 1000).unwrap();
        assert_eq!(
            (card.employee_id, card.recorded_by_user_id, card.pos_user_id),
            (3, Some(2), Some(7))
        );
        assert_eq!(card.to_place.as_deref(), Some("outside"));
        let cash = create("customer_deposit", "cash", Some(4), 1001).unwrap();
        assert_eq!(
            (cash.to_place.as_deref(), cash.to_place_id),
            (Some("drawer"), Some(9))
        );
        assert!(create("customer_payment", "cash", Some(4), 1001).is_err());
        assert!(create("customer_payment", "cash", None, 1000).is_err());
        assert!(create("drop", "card", None, 1000).is_err());
        assert!(create("expense", "cash", Some(4), 1000).is_err());
    }
    #[test]
    fn a_delivery_on_account_owes_the_supplier_and_moves_no_cash() {
        let create = |fields: Input, amount| {
            draft(
                Input {
                    client_entry_id: Some("offline-1".into()),
                    branch_id: Some(5),
                    session_id: Some(9),
                    r#type: Some("delivery_on_account".into()),
                    ..fields
                },
                1,
                2,
                Actor {
                    employee: 3,
                    roster: None,
                },
                CurrencyAmount(amount),
                None,
            )
        };
        let named = || Input {
            supplier_name: Some("Dairy".into()),
            ..Default::default()
        };
        let entry = create(named(), 12_340).unwrap();
        assert_eq!(
            (
                entry.from_place.as_deref(),
                entry.from_place_id,
                entry.to_place.as_deref(),
                entry.payment_method.as_str()
            ),
            (Some("payable"), None, Some("outside"), "on_account")
        );
        let by_id = Input {
            supplier_id: Some(4),
            category_id: Some(6),
            due_date: Some("2027-02-01".into()),
            ..Default::default()
        };
        assert_eq!(due_date(&by_id), NaiveDate::from_ymd_opt(2027, 2, 1));
        assert!(create(by_id, 12_340).is_ok());
        assert!(draft(
            Input {
                branch_id: Some(5),
                session_id: Some(9),
                r#type: Some("delivery_on_account".into()),
                ..named()
            },
            1,
            2,
            Actor {
                employee: 3,
                roster: None,
            },
            CurrencyAmount(12_340),
            None,
        )
        .is_err());
        for (fields, amount) in [
            (Input::default(), 12_340),
            (named(), 12_345),
            (
                Input {
                    payment_method: Some("cash".into()),
                    ..named()
                },
                12_340,
            ),
            (
                Input {
                    due_date: Some("01/02/2027".into()),
                    ..named()
                },
                12_340,
            ),
            (
                Input {
                    source: Some("safe".into()),
                    ..named()
                },
                12_340,
            ),
        ] {
            assert!(create(fields, amount).is_err());
        }
        let expense = |fields: Input| {
            draft(
                Input {
                    branch_id: Some(5),
                    session_id: Some(9),
                    r#type: Some("expense".into()),
                    ..fields
                },
                1,
                2,
                Actor {
                    employee: 3,
                    roster: None,
                },
                CurrencyAmount(1000),
                None,
            )
        };
        assert!(expense(Input {
            due_date: Some("2027-02-01".into()),
            ..Default::default()
        })
        .is_err());
        assert!(expense(Input {
            payment_method: Some("on_account".into()),
            ..Default::default()
        })
        .is_err());
    }
    #[test]
    fn goods_need_the_client_key_that_makes_them_count_once() {
        use voxie_contracts::contracts::pos::cash::v1::types::RegisterEntryItem;
        let goods = |key: Option<&str>| {
            draft(
                Input {
                    client_entry_id: key.map(Into::into),
                    branch_id: Some(5),
                    session_id: Some(9),
                    r#type: Some("expense".into()),
                    items: vec![RegisterEntryItem {
                        product_id: Some(11),
                        quantity: Some("1.5".into()),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
                1,
                2,
                Actor {
                    employee: 3,
                    roster: None,
                },
                CurrencyAmount(1000),
                None,
            )
        };
        assert!(goods(None).is_err());
        assert_eq!(goods(Some("offline-1")).unwrap().items.len(), 1);
    }
}
pub fn text(v: &Option<String>) -> &str {
    v.as_deref().unwrap_or_default().trim()
}
/// The due date a delivery on account was given, or None when it has none.
/// A date that is not YYYY-MM-DD refuses the entry in [`draft`].
pub fn due_date(r: &Input) -> Option<NaiveDate> {
    onion_platform::dates::parse_date_strict(text(&r.due_date))
}
pub mod undo {
    /// The entries a cashier may undo at the till. Anything else moved more
    /// than the drawer's cash, so a type is refused until it is listed here.
    pub fn by_cashier(kind: &str) -> bool {
        matches!(
            kind,
            "cash_in" | "cash_out" | "expense" | "drop" | "swap_out" | "swap_in"
        )
    }
}
pub mod review {
    /// The entries a manager looks back at. A type is neither listed nor
    /// decided on until it is here. `swap_out` stands for both legs of a swap.
    const TYPES: [&str; 8] = [
        "expense",
        "cash_in",
        "cash_out",
        "drop",
        "swap_out",
        "customer_payment",
        "customer_deposit",
        "delivery_on_account",
    ];

    pub fn reviewed(kind: &str) -> bool {
        TYPES.contains(&kind)
    }

    /// Money a cashier took out needs a place to come back from once it is
    /// rejected, a customer's payment has settled what they owe, and a delivery
    /// on account has opened a bill, so those can only be confirmed.
    pub fn rejectable(kind: &str) -> bool {
        matches!(kind, "expense" | "cash_in" | "drop" | "swap_out")
    }

    /// The reviewed types among those a till says it can show.
    pub fn wanted(types: &str) -> Vec<&'static str> {
        let asked: Vec<&str> = types.split(',').map(str::trim).collect();
        if asked.iter().all(|kind| kind.is_empty()) {
            return vec!["expense"];
        }
        TYPES
            .into_iter()
            .filter(|kind| asked.contains(kind))
            .collect()
    }
}
pub fn customer(kind: &str) -> bool {
    matches!(kind, "customer_payment" | "customer_deposit")
}
pub fn occurred(raw: &str) -> Result<Option<DateTime<Utc>>, &'static str> {
    if raw.is_empty() {
        return Ok(None);
    }
    let at = DateTime::parse_from_rfc3339(raw)
        .map_err(|_| "occurred_at must be an RFC 3339 time")?
        .with_timezone(&Utc);
    if at.timestamp() <= -62135596800 && at.timestamp_millis() <= -62135596800000 {
        return Err("occurred_at must be when the entry was made");
    }
    Ok(Some(at))
}
pub fn draft(
    r: Input,
    business_id: i64,
    device: i64,
    actor: Actor,
    amount: CurrencyAmount,
    occurred: Option<DateTime<Utc>>,
) -> Result<CashMovement, Failure> {
    let kind = text(&r.r#type);
    let client = text(&r.client_entry_id);
    let delivery = kind == super::delivery::KIND;
    // Only an expense and a delivery on account name a supplier, a category
    // and goods.
    let supplied = kind == "expense" || delivery;
    let method = match text(&r.payment_method) {
        "" if delivery => "on_account",
        "" => "cash",
        v => v,
    };
    let currency = text(&r.currency).to_ascii_uppercase();
    let category_id = r.category_id.filter(|id| *id != 0);
    let supplier_id = r.supplier_id.filter(|id| *id > 0);
    let supplier_name = text(&r.supplier_name);
    let order = r.purchase_order_id.filter(|id| *id > 0);
    let goods = !r.items.is_empty() || r.purchase_order_id.is_some();
    if (r.client_entry_id.is_some() && !(8..=64).contains(&client.len()))
        || ((customer(kind) || goods || delivery) && r.client_entry_id.is_none())
        || amount.0 <= 0
        || actor.employee <= 0
        || business_id <= 0
        || customer(kind) != r.customer_id.is_some()
        || category_id.is_some() && !supplied
        || (supplier_id.is_some() || !supplier_name.is_empty()) && !supplied
        || delivery && supplier_id.is_none() && supplier_name.is_empty()
        || goods && !supplied
        || r.purchase_order_id.is_some() && (order.is_none() || r.items.is_empty())
        || super::goods::lines(&r.items, order).is_none()
        || delivery != (method == "on_account")
        || !delivery
            && method != "cash"
            && (!customer(kind) || !matches!(method, "card" | "omt" | "whish"))
        || (kind == "customer_payment" || delivery) && !amount.fits(2)
        || !text(&r.due_date).is_empty() && (!delivery || due_date(&r).is_none())
        || occurred.is_some_and(|v| v > Utc::now() + chrono::Duration::minutes(10))
        || !currency.is_empty()
            && (currency.len() != 3 || !currency.bytes().all(|v| v.is_ascii_uppercase()))
        || !Quotes::valid_till_rate(r.exchange_rate.as_deref())
    {
        return Err(Failure::Invalid);
    }
    let drawer = ("drawer", r.session_id);
    let safe = ("safe", r.branch_id);
    let outside = ("outside", None);
    let (from, to) = match (kind, text(&r.source)) {
        ("swap_out", "") => (drawer, ("exchange", None)),
        ("swap_in", "") => (("exchange", None), drawer),
        ("drop", "") => (drawer, safe),
        ("cash_out" | "expense", "") => (drawer, outside),
        (super::delivery::KIND, "") => (("payable", None), outside),
        ("cash_in", "" | "outside") => (outside, drawer),
        ("cash_in", "safe") => (safe, drawer),
        (_, "") if customer(kind) => (outside, if method == "cash" { drawer } else { outside }),
        _ => return Err(Failure::Invalid),
    };
    let optional = |s: Option<String>| s.filter(|v| !v.is_empty());
    Ok(CashMovement {
        business_id,
        branch_id: r.branch_id.unwrap_or_default(),
        terminal_id: r.terminal_id.filter(|v| *v != 0),
        session_id: r.session_id.unwrap_or_default(),
        employee_id: actor.employee,
        pos_user_id: actor.roster,
        recorded_by_user_id: Some(device),
        client_entry_id: r.client_entry_id.as_ref().map(|_| client.into()),
        r#type: kind.into(),
        customer_id: r.customer_id,
        amount: amount.float64(),
        currency,
        exchange_rate: r.exchange_rate,
        payment_method: method.into(),
        category_id,
        supplier_id,
        supplier_name: optional(Some(supplier_name.into())),
        purchase_order_id: order,
        items: r.items,
        from_place: Some(from.0.into()),
        from_place_id: from.1,
        to_place: Some(to.0.into()),
        to_place_id: to.1,
        reference_number: optional(r.reference_number),
        receipt_name: optional(r.receipt_name),
        description: optional(r.description),
        reason: optional(r.reason),
        note: optional(Some(text(&r.note).into())),
        review_status: "pending".into(),
        ..Default::default()
    })
}

pub(super) struct LegacyTill {
    pub branch: i64,
    pub session: i64,
    pub terminal: i64,
}

impl LegacyTill {
    pub fn parse(branch: Option<i64>, session: Option<i64>, terminal: Option<i64>) -> Option<Self> {
        Some(Self {
            branch: branch.filter(|id| *id > 0)?,
            session: session.filter(|id| *id > 0)?,
            terminal: terminal.filter(|id| *id > 0)?,
        })
    }
}

pub(super) struct LegacyLink {
    pub queue: String,
    pub till: LegacyTill,
    pub movement: i64,
    pub kind: String,
    pub amount: CurrencyAmount,
    pub currency: String,
    pub reason: String,
    pub evidence: String,
}

impl LegacyLink {
    pub fn parse(r: super::LinkLegacyCashMovementRequest) -> Option<Self> {
        let suffix = r.queue_id.strip_prefix("cm_")?;
        let amount = CurrencyAmount::parse(&r.amount).ok()?;
        if suffix.is_empty()
            || r.queue_id.len() > 64
            || !suffix
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
            || !matches!(r.r#type.as_str(), "drop" | "cash_out" | "cash_in")
            || r.amount.len() > 24
            || amount.0 <= 0
            || r.currency.len() != 3
            || !r.currency.bytes().all(|b| b.is_ascii_uppercase())
            || r.reason.trim().is_empty()
            || r.reason.chars().count() > 2000
            || r.evidence.trim().is_empty()
            || r.evidence.chars().count() > 255
        {
            return None;
        }
        Some(Self {
            queue: r.queue_id,
            till: LegacyTill::parse(r.branch_id, r.session_id, r.terminal_id)?,
            movement: r.movement_id.filter(|id| *id > 0)?,
            kind: r.r#type,
            amount,
            currency: r.currency,
            reason: r.reason,
            evidence: r.evidence,
        })
    }
}
