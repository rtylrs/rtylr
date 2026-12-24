use crate::{
    domain::{build, Error},
    infrastructure::Ledger,
};
use chrono::NaiveDate;
use onion_platform::tenant::TenantResolver;
use onion_pos_orders::application::{resume::Gate, Orders};
use std::sync::Arc;
use voxie_contracts::contracts::pos::customer_statement::v1::types::GetCustomerStatementResponse;

pub struct Statements {
    pub tenant: Arc<dyn TenantResolver>,
    pub orders: Orders,
    pub gate: Arc<Gate>,
    pub ledger: Ledger,
}
impl Statements {
    pub async fn read(
        &self,
        b: i64,
        c: i64,
        from: NaiveDate,
        to: Option<NaiveDate>,
    ) -> Result<GetCustomerStatementResponse, Error> {
        let zero = NaiveDate::from_ymd_opt(1, 1, 1).unwrap();
        let end = NaiveDate::from_ymd_opt(9000, 1, 1).unwrap();
        let to = to.filter(|d| *d != zero);
        let last = to.unwrap_or(end);
        if from == zero || last < from || last > end {
            return Err(Error::Period);
        }
        let (customer_name, customer_phone) = self.ledger.contact(b, c).await?;
        for attempt in 0..2 {
            let accounts = self.ledger.accounts(b, c, from, last).await?;
            match build(accounts, to.is_none()) {
                Err(Error::Mismatch) if attempt == 0 => continue,
                result => {
                    return Ok(GetCustomerStatementResponse {
                        customer_name,
                        customer_phone,
                        statements: result?,
                    })
                }
            }
        }
        Err(Error::Mismatch)
    }
}
