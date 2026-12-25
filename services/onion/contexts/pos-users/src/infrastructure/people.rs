use super::Users;
use crate::domain::Operator;
use onion_platform::pos_history::{self, Line};

impl Users {
    pub async fn terminal_at(&self, k: Operator, terminal: i64) -> sqlx::Result<bool> {
        sqlx::query_scalar::<_, i64>(
            "SELECT CAST(EXISTS(SELECT 1 FROM pos_terminals WHERE business_id=? AND branch_id=? AND id=?) AS SIGNED)",
        )
        .bind(k.business)
        .bind(k.location)
        .bind(terminal)
        .fetch_one(&self.0)
        .await
        .map(|found| found != 0)
    }
    /// The chosen employee's roster row, whether or not they still work here.
    async fn roster_row(&self, k: Operator) -> sqlx::Result<Option<i64>> {
        sqlx::query_scalar(
            "SELECT id FROM pos_users WHERE business_id=? AND location_id=? AND user_id=? LIMIT 1",
        )
        .bind(k.business)
        .bind(k.location)
        .bind(k.user)
        .fetch_optional(&self.0)
        .await
    }
    /// Records a PIN that was not accepted, for an employee of this roster only:
    /// made up user ids would otherwise fill the History.
    pub async fn refused(&self, k: Operator, mut line: Line) {
        match self.roster_row(k).await {
            Ok(Some(row)) => {
                line.entity = Some(row);
                self.record(&line).await;
            }
            Ok(None) => {}
            Err(error) => eprintln!(
                "POS History {} of business {} not recorded: {error}",
                line.action, k.business
            ),
        }
    }
    pub async fn record(&self, line: &Line) {
        pos_history::write_quietly(&self.0, line).await
    }
    pub async fn record_or_fail(&self, line: &Line) -> sqlx::Result<()> {
        pos_history::write(&mut *self.0.acquire().await?, line).await
    }
}
