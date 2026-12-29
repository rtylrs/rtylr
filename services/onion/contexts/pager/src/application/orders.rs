use super::{
    can_manage_orders, AuthUser, NaiveDateTime, Pager, PagerError, Scan, Settings, Ticket,
};
use crate::domain::orders::{estimate, short_number, stage, status};
use chrono::{Duration, Utc};
use onion_pos_orders::domain::{OrderError, Snapshot};

impl From<OrderError> for PagerError {
    fn from(error: OrderError) -> Self {
        match error {
            OrderError::Missing => Self::OrderMissing,
            OrderError::Internal => Self::Internal,
            _ => Self::OrderRefused,
        }
    }
}

impl Pager {
    async fn expected(
        &self,
        business: i64,
        order: &Snapshot,
        settings: &Settings,
        now: NaiveDateTime,
    ) -> Option<NaiveDateTime> {
        let prep = self
            .venues
            .prep(business, order.location, &order.menu_items)
            .await
            .unwrap_or_default();
        let base = if prep > 0 {
            prep
        } else {
            settings.prep_minutes.into()
        };
        let mut load = Vec::new();
        if settings.orders_per_15min > 0 {
            for slot in 0..8 {
                let Ok(count) = self.venues.load(business, now, slot).await else {
                    break;
                };
                load.push(count);
            }
        }
        let extra = if settings.busy_until.is_some_and(|until| until > now) {
            settings.busy_extra_minutes.max(0)
        } else {
            0
        };
        let minutes = estimate(base, settings.orders_per_15min.into(), &load, extra.into());
        (minutes > 0).then(|| now + Duration::minutes(minutes))
    }

    pub async fn counter(&self, user: &AuthUser, id: i64) -> Result<Ticket, PagerError> {
        let business = self.business(user).await?;
        if !can_manage_orders(user) {
            return Err(PagerError::Forbidden);
        }
        let settings = self.venues.settings(business).await?;
        if !settings.enabled || !settings.counter_orders {
            return Err(PagerError::CounterOff);
        }
        self.open_order(business, id, "counter", "", settings).await
    }

    pub async fn menu_order(
        &self,
        business: i64,
        id: i64,
        fulfillment: &str,
    ) -> Result<Option<String>, PagerError> {
        let settings = self.venues.settings(business).await?;
        if !settings.enabled
            || !settings.menu_orders
            || !settings.menu_order_types.iter().any(|s| s == fulfillment)
        {
            return Ok(None);
        }
        Ok(Some(
            self.open_order(business, id, "menu", fulfillment, settings)
                .await?
                .token,
        ))
    }

    async fn open_order(
        &self,
        business: i64,
        id: i64,
        source: &str,
        fulfillment: &str,
        settings: Settings,
    ) -> Result<Ticket, PagerError> {
        if let Some(t) = self.venues.order_ticket(business, id).await? {
            return Ok(t);
        }
        let order = self.orders.repository.snapshot(business, id).await?;
        let stage = match stage(&order) {
            "" | "pending" if source == "counter" => "confirmed",
            "" => "pending",
            s => s,
        };
        let now = Utc::now().naive_utc();
        let mut t = Ticket {
            business,
            label: short_number(&order.number),
            kind: "number".into(),
            status: status(stage).into(),
            source: source.into(),
            token: Scan::token()?,
            created: now,
            order: Some(id),
            order_status: stage.into(),
            accepted: (stage != "pending").then_some(now),
            expected: self.expected(business, &order, &settings, now).await,
            ..Default::default()
        };
        if let Some(inserted) = self.venues.create_order(&t, fulfillment).await? {
            t.id = inserted;
            return Ok(t);
        }
        self.venues
            .order_ticket(business, id)
            .await?
            .ok_or(PagerError::TicketNotFound)
    }

    pub async fn order_status(
        &self,
        user: &AuthUser,
        id: i64,
        action: &str,
        reason: &str,
    ) -> Result<Ticket, PagerError> {
        if !can_manage_orders(user) {
            return Err(PagerError::Forbidden);
        }
        let business = self.business(user).await?;
        if !matches!(
            action,
            "confirmed" | "preparing" | "ready" | "served" | "cancelled"
        ) {
            return Err(PagerError::InvalidOrderStatus);
        }
        let ticket = self
            .staff_ticket(business, id, Utc::now().naive_utc())
            .await?;
        let order = ticket.order.ok_or(PagerError::NotOrder)?;
        if !matches!(ticket.status.as_str(), "waiting" | "ready") {
            return Err(PagerError::InvalidTransition);
        }
        self.orders.set_status(business, order, action).await?;
        // The reason is saved with the cancelled step: a refused cancel must leave none.
        let reason: String = reason.trim().chars().take(120).collect();
        if self.sync_step(business, order, &reason).await.is_err() {
            eprintln!("Pager order sync failed")
        }
        self.staff_ticket(business, id, Utc::now().naive_utc())
            .await
    }

    pub async fn sync_order(&self, business: i64, id: i64) -> Result<(), PagerError> {
        self.sync_step(business, id, "").await
    }

    async fn sync_step(
        &self,
        business: i64,
        id: i64,
        cancel_reason: &str,
    ) -> Result<(), PagerError> {
        let Some(mut t) = self.venues.order_ticket(business, id).await? else {
            return Ok(());
        };
        let order = match self.orders.repository.snapshot(business, id).await {
            Ok(order) => Some(order),
            Err(OrderError::Missing) => None,
            Err(e) => return Err(e.into()),
        };
        let stage = order.as_ref().map(stage).unwrap_or("cancelled");
        let now = Utc::now().naive_utc();
        t.expire(now);
        if stage.is_empty()
            || stage == t.order_status
            || !matches!(t.status.as_str(), "waiting" | "ready")
        {
            return Ok(());
        }
        t.order_status = stage.into();
        t.status = status(stage).into();
        if stage == "cancelled" && !cancel_reason.is_empty() {
            t.cancel_reason = cancel_reason.into();
        }
        let alert = matches!(stage, "confirmed" | "preparing" | "ready" | "cancelled");
        if alert {
            t.alert = Some(now);
            t.acknowledged = None;
        }
        if matches!(stage, "confirmed" | "preparing") {
            t.ready = None;
            t.reminded = None;
            if t.accepted.is_none() {
                t.accepted = Some(now);
                if let (Some(order), Ok(settings)) =
                    (order.as_ref(), self.venues.settings(business).await)
                {
                    t.expected = self
                        .expected(business, order, &settings, now)
                        .await
                        .or(t.expected);
                }
            }
        } else if stage == "ready" {
            t.ready = Some(now);
            t.reminded = None;
        }
        self.venues.save_step(&t).await?;
        if alert {
            self.notify(&t, stage, stage == "ready")
        }
        if stage == "collected" && self.venues.forget(&t).await.is_err() {
            eprintln!("Pager subscription cleanup failed")
        }
        Ok(())
    }
}
#[async_trait::async_trait]
impl onion_pos_orders::application::OrderObserver for Pager {
    async fn menu_ticket(&self, business: i64, id: i64, mode: &str) -> Option<String> {
        self.menu_order(business, id, mode)
            .await
            .unwrap_or_else(|_| {
                eprintln!("menu order ticket not opened");
                None
            })
    }
    async fn changed(&self, business: i64, id: i64) {
        if self.sync_order(business, id).await.is_err() {
            eprintln!("Pager order sync failed")
        }
    }
}
