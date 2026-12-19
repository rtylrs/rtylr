use onion_platform::tenant::TenantResolver;
use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{Bill, BillError, BillInput};

pub const DEFAULT_LIST_LIMIT: i32 = 50;
pub const MAX_LIST_LIMIT: i32 = 500;
const MAX_LIST_OFFSET: i64 = (1 << 31) - 1;

#[derive(Debug, Clone)]
pub struct BillPage {
    pub bills: Vec<Bill>,
    pub page: i64,
    pub page_size: i64,
    pub has_more: bool,
}

#[async_trait]
pub trait BillRepository: Send + Sync {
    async fn list(&self, business_id: i64) -> Result<Vec<Bill>, BillError>;
    async fn list_paginated(
        &self,
        business_id: i64,
        limit: i32,
        offset: i32,
    ) -> Result<Vec<Bill>, BillError>;
    async fn list_by_purchase_order(
        &self,
        business_id: i64,
        purchase_order_id: i64,
    ) -> Result<Vec<Bill>, BillError>;
    async fn count_by_purchase_order(
        &self,
        business_id: i64,
        purchase_order_id: i64,
    ) -> Result<i64, BillError>;
    async fn sum_by_status(&self, business_id: i64, status: &str) -> Result<i64, BillError>;
    async fn count_by_status(&self, business_id: i64) -> Result<HashMap<String, i64>, BillError>;
    async fn get(&self, business_id: i64, id: i64) -> Result<Bill, BillError>;
    async fn delete(&self, business_id: i64, id: i64) -> Result<(), BillError>;
    async fn create(&self, business_id: i64, input: &BillInput) -> Result<i64, BillError>;
    async fn update(&self, business_id: i64, id: i64, input: &BillInput) -> Result<(), BillError>;
}

pub struct BillsService {
    repository: Arc<dyn BillRepository>,
    tenant: Arc<dyn TenantResolver>,
}

impl BillsService {
    pub fn new(repository: Arc<dyn BillRepository>, tenant: Arc<dyn TenantResolver>) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list(&self, business_id: i64) -> Result<Vec<Bill>, BillError> {
        self.repository.list(business_id).await
    }

    pub async fn list_paginated(
        &self,
        business_id: i64,
        limit: i32,
        offset: i32,
    ) -> Result<Vec<Bill>, BillError> {
        let limit = if limit <= 0 {
            DEFAULT_LIST_LIMIT
        } else if limit > MAX_LIST_LIMIT {
            MAX_LIST_LIMIT
        } else {
            limit
        };
        let offset = if offset < 0 { 0 } else { offset };
        self.repository
            .list_paginated(business_id, limit, offset)
            .await
    }

    pub async fn list_page(
        &self,
        business_id: i64,
        page: i64,
        page_size: i64,
    ) -> Result<BillPage, BillError> {
        let (page, page_size, offset) = normalize_list_page(page, page_size);
        let mut bills = self
            .repository
            .list_paginated(business_id, (page_size + 1) as i32, offset)
            .await?;
        let has_more = bills.len() as i64 > page_size;
        if has_more {
            bills.truncate(page_size as usize);
        }
        Ok(BillPage {
            bills,
            page,
            page_size,
            has_more,
        })
    }

    pub async fn list_filtered_page(
        &self,
        business_id: i64,
        supplier_id: Option<i64>,
        purchase_order_id: Option<i64>,
        page: i64,
        page_size: i64,
    ) -> Result<BillPage, BillError> {
        if supplier_id.is_none() && purchase_order_id.is_none() {
            return self.list_page(business_id, page, page_size).await;
        }

        let (page, page_size, offset) = normalize_list_page(page, page_size);
        let mut filtered = Vec::new();
        let mut scan_offset: i32 = 0;
        loop {
            let rows = self
                .repository
                .list_paginated(business_id, MAX_LIST_LIMIT, scan_offset)
                .await?;
            let row_count = rows.len();
            for bill in rows {
                if let Some(supplier_id) = supplier_id {
                    if bill.supplier_id != supplier_id {
                        continue;
                    }
                }
                if let Some(purchase_order_id) = purchase_order_id {
                    if bill.purchase_order_id != Some(purchase_order_id) {
                        continue;
                    }
                }
                filtered.push(bill);
            }
            if row_count < MAX_LIST_LIMIT as usize {
                break;
            }
            if scan_offset > i32::MAX - MAX_LIST_LIMIT {
                break;
            }
            scan_offset += MAX_LIST_LIMIT;
        }

        let total = filtered.len() as i64;
        let mut start = i64::from(offset);
        if start > total {
            start = total;
        }
        let mut end = start + page_size;
        if end > total {
            end = total;
        }
        let selected = if start == end {
            Vec::new()
        } else {
            filtered[start as usize..end as usize].to_vec()
        };
        Ok(BillPage {
            bills: selected,
            page,
            page_size,
            has_more: end < total,
        })
    }

    pub async fn get_bill(&self, business_id: i64, id: i64) -> Result<Bill, BillError> {
        self.repository.get(business_id, id).await
    }

    pub async fn delete_bill(&self, business_id: i64, id: i64) -> Result<(), BillError> {
        self.repository.delete(business_id, id).await
    }

    pub async fn create(&self, business_id: i64, input: &BillInput) -> Result<i64, BillError> {
        self.repository.create(business_id, input).await
    }

    pub async fn update(
        &self,
        business_id: i64,
        id: i64,
        input: &BillInput,
    ) -> Result<(), BillError> {
        self.repository.update(business_id, id, input).await
    }

    pub async fn list_by_purchase_order(
        &self,
        business_id: i64,
        purchase_order_id: i64,
    ) -> Result<Vec<Bill>, BillError> {
        self.repository
            .list_by_purchase_order(business_id, purchase_order_id)
            .await
    }

    pub async fn count_by_purchase_order(
        &self,
        business_id: i64,
        purchase_order_id: i64,
    ) -> Result<i64, BillError> {
        self.repository
            .count_by_purchase_order(business_id, purchase_order_id)
            .await
    }

    pub async fn sum_by_status(&self, business_id: i64, status: &str) -> Result<i64, BillError> {
        self.repository.sum_by_status(business_id, status).await
    }

    pub async fn count_by_status(
        &self,
        business_id: i64,
    ) -> Result<HashMap<String, i64>, BillError> {
        self.repository.count_by_status(business_id).await
    }
}

fn normalize_list_page(page: i64, page_size: i64) -> (i64, i64, i32) {
    let mut number = page;
    let mut size = page_size;
    if number < 1 {
        number = 1;
    }
    if size < 1 {
        size = i64::from(DEFAULT_LIST_LIMIT);
    }
    if size > i64::from(MAX_LIST_LIMIT) {
        size = i64::from(MAX_LIST_LIMIT);
    }
    let offset = if number > 1 && number - 1 > MAX_LIST_OFFSET / size {
        MAX_LIST_OFFSET
    } else {
        (number - 1) * size
    };
    (number, size, offset as i32)
}
