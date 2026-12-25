use crate::{
    domain::flags::{edited, short_close, too_many_voids, Breach, Line, COUNTED, REVIEWED, VOIDED},
    infrastructure::{
        flags::{Cursor, FlagStore, PAGE},
        people::Reviewers,
    },
};
use onion_notifications::{application::Inbox, domain::Event};
use onion_pos_sessions::domain::minor_units;
use onion_pos_settings::{application::PosSettingsService, domain::FlagLimits};

pub const JOB_NAME: &str = "pos.history.flags";
/// How long a line that cannot be checked is tried again.
const RETRY_HOURS: i64 = 24;

/// Checks new History lines against each business's limits. It runs apart from
/// the sale and the History write, so no failure here can undo or delay them.
pub struct FlagCheck {
    pub store: FlagStore,
    pub settings: PosSettingsService,
    pub reviewers: Reviewers,
    pub inbox: Inbox,
}

impl FlagCheck {
    pub async fn run(&self) -> Result<(), String> {
        let text = |error: sqlx::Error| error.to_string();
        let newest = self.store.newest().await.map_err(text)?;
        let Some(cursor) = self.store.cursor().await.map_err(text)? else {
            // What happened before the first run is not news.
            return self.store.save_cursor(newest, newest).await.map_err(text);
        };
        let mut failed = 0;
        for (business, start) in self.store.due(&cursor).await.map_err(text)? {
            match self.check(business, start, &cursor).await {
                Ok(()) => self.store.release(business).await.map_err(text)?,
                Err((last, error)) => {
                    failed += 1;
                    eprintln!("{JOB_NAME}: business {business} stopped after line {last}: {error}");
                    self.store.hold(business, last).await.map_err(text)?;
                }
            }
        }
        // Lines up to `newest` wait for the next run, which gives a slower
        // transaction with a lower id time to commit.
        self.store
            .save_cursor(cursor.seen, newest)
            .await
            .map_err(text)?;
        if failed > 0 {
            return Err(format!("{failed} businesses will be tried again"));
        }
        Ok(())
    }

    /// On an error, returns the line to start after next time.
    async fn check(&self, business: i64, start: i64, cursor: &Cursor) -> Result<(), (i64, String)> {
        let mut last = start;
        let at = |last: i64| move |error: sqlx::Error| (last, error.to_string());
        if !self
            .store
            .register_enabled(business)
            .await
            .map_err(at(last))?
        {
            return Ok(());
        }
        let (limits, base) = self
            .settings
            .flag_limits(business)
            .await
            .map_err(|error| (last, format!("{error:?}")))?;
        loop {
            let lines = self
                .store
                .lines(business, last, cursor.seen)
                .await
                .map_err(at(last))?;
            let more = lines.len() == PAGE;
            for line in lines {
                let id = line.id;
                let age = line.age;
                if let Err(error) = self.check_line(business, line, &limits, &base).await {
                    if age < RETRY_HOURS {
                        return Err((last, error));
                    }
                    eprintln!("{JOB_NAME}: gave up on line {id} of business {business}: {error}");
                }
                last = id;
            }
            if !more {
                return Ok(());
            }
        }
    }

    async fn check_line(
        &self,
        business: i64,
        mut line: Line,
        limits: &FlagLimits,
        base: &str,
    ) -> Result<(), String> {
        let text = |error: sqlx::Error| error.to_string();
        let breach = match line.action.as_str() {
            VOIDED => {
                let (Some(session), Some(_)) = (line.session, limits.voids_per_shift) else {
                    return Ok(());
                };
                let count = self.store.voids(business, session, line.employee).await;
                too_many_voids(count.map_err(text)?, limits)
            }
            COUNTED => short_close(&line.after, limits, base),
            REVIEWED if limits.edits_after_close && edited(&line.before, &line.after) => {
                let entry = self.store.closed_entry(business, &line).await;
                entry.map_err(text)?.map(|(terminal, session)| {
                    line.terminal = terminal;
                    line.session = Some(session);
                    Breach::EditAfterClose
                })
            }
            _ => None,
        };
        let Some(breach) = breach else {
            return Ok(());
        };
        if self
            .store
            .flag(business, &line, &breach)
            .await
            .map_err(text)?
        {
            self.tell(business, &line, &breach).await?;
        }
        Ok(())
    }

    async fn tell(&self, business: i64, line: &Line, breach: &Breach) -> Result<(), String> {
        let chosen = self
            .settings
            .register_reviewers(business)
            .await
            .map_err(|error| format!("{error:?}"))?;
        let people = self
            .reviewers
            .for_flag(business, line.branch, line.employee, &chosen)
            .await?;
        if people.is_empty() {
            return Ok(());
        }
        let (event, title, body) = match breach {
            Breach::Voids(count) => (
                "voids_flagged",
                "Many voids in one shift",
                count.to_string(),
            ),
            Breach::ShortClose(amount, currency) => (
                "short_close_flagged",
                "Register closed short",
                format!("{} {currency}", amount.format(minor_units(currency))),
            ),
            Breach::EditAfterClose => (
                "edit_flagged",
                "Register entry changed after close",
                String::new(),
            ),
        };
        let place = self.store.place(business, line.branch).await;
        self.inbox
            .notify(
                &Event {
                    business,
                    app: "pos".into(),
                    event: format!("pos.history.{event}"),
                    actor: line.employee,
                    subject_type: "pos_location".into(),
                    subject_id: line.branch,
                    subject_title: place.map_err(|error| error.to_string())?,
                    title: title.into(),
                    body,
                    needs_action: true,
                    dedupe: breach.key(line),
                    ..Default::default()
                },
                people,
            )
            .await?;
        Ok(())
    }
}
