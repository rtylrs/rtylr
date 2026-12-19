use chrono::{NaiveDate, NaiveDateTime};
use onion_pos_sessions::domain::{minor_units, CurrencyAmount};
use std::collections::{BTreeMap, HashMap};
use voxie_contracts::contracts::pos::customer_statement::v1::types::{
    CurrencyStatement, StatementLine,
};

#[derive(Debug, PartialEq)]
pub enum Error {
    Period,
    Missing,
    TooLong,
    Mismatch,
    Storage,
}

#[derive(Default, PartialEq, Clone, Copy)]
pub struct Position {
    pub owed: i64,
    pub credit: i64,
}

impl Position {
    fn add(&mut self, p: Self) {
        self.owed = self.owed.wrapping_add(p.owed);
        self.credit = self.credit.wrapping_add(p.credit);
    }
    fn net(self) -> i64 {
        self.owed.wrapping_sub(self.credit)
    }
}
pub struct Entry {
    pub day: NaiveDate,
    pub recorded: NaiveDateTime,
    pub group: String,
    pub delta: Position,
    pub line: StatementLine,
}
#[derive(Default)]
pub struct Account {
    pub opening: Position,
    pub recorded: Position,
    pub kept: Position,
    pub entries: Vec<Entry>,
}
pub type Accounts = BTreeMap<String, Account>;

#[derive(Debug, PartialEq)]
pub enum DepositError {
    Invalid,
    Missing,
    ReferenceReused,
    Storage,
}
#[derive(Debug, PartialEq)]
pub struct Receipt {
    pub transaction_id: i64,
    pub currency: String,
    pub amount: String,
    pub balance: String,
}
pub struct Deposit<'a> {
    pub customer: i64,
    pub currency: &'a str,
    pub amount: &'a str,
    pub reference: &'a str,
    pub register_entry: i64,
    pub location: i64,
    pub recorded_by: i64,
    pub note: &'a str,
}
impl Deposit<'_> {
    pub fn validate(&self) -> Result<CurrencyAmount, DepositError> {
        let amount = CurrencyAmount::parse(self.amount).map_err(|_| DepositError::Invalid)?;
        if self.customer <= 0
            || self.reference.trim().is_empty()
            || self.reference.trim().len() > 64
            || self.note.len() > 500
            || !onion_pos_sessions::domain::is_cash_currency(self.currency)
            || amount.0 <= 0
            || !amount.fits(minor_units(self.currency))
        {
            return Err(DepositError::Invalid);
        }
        Ok(amount)
    }
}

pub fn build(accounts: Accounts, current: bool) -> Result<Vec<CurrencyStatement>, Error> {
    let mut result = Vec::new();
    for (currency, a) in accounts {
        if a.recorded != a.kept {
            return Err(Error::Mismatch);
        }
        let mut groups = HashMap::<String, usize>::new();
        let mut entries = Vec::<Entry>::new();
        for e in a.entries {
            if !e.group.is_empty() {
                if let Some(&idx) = groups.get(&e.group) {
                    let first = &mut entries[idx];
                    first.delta.add(e.delta);
                    first.recorded = first.recorded.min(e.recorded);
                    if first.line.number != e.line.number {
                        first.line.number.clear()
                    }
                    if first.line.method.is_empty() {
                        first.line.method = e.line.method
                    }
                    continue;
                }
                groups.insert(e.group.clone(), entries.len());
            }
            entries.push(e);
        }
        entries.sort_by_key(|e| (e.day, e.recorded));
        let minor = minor_units(&currency);
        let fmt = |v| {
            let amount = CurrencyAmount(v);
            if amount.fits(minor) {
                amount.format(minor)
            } else {
                amount.string()
            }
        };
        let mut balance = a.opening;
        let mut lines = Vec::new();
        for mut e in entries {
            balance.add(e.delta);
            e.line.date = e.day.to_string();
            e.line.amount = fmt(e.delta.net());
            e.line.balance = fmt(balance.net());
            lines.push(e.line);
        }
        if current && balance != a.kept {
            return Err(Error::Mismatch);
        }
        if lines.is_empty() && balance == Position::default() {
            continue;
        }
        result.push(CurrencyStatement {
            currency,
            opening_balance: fmt(a.opening.net()),
            closing_balance: fmt(balance.net()),
            owed: fmt(balance.owed),
            store_credit: fmt(balance.credit),
            lines,
        });
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn deposits_enforce_currency_precision_and_replay_key() {
        let mut input = Deposit {
            customer: 7,
            currency: " kwd ",
            amount: "1.234",
            reference: "receipt-1",
            register_entry: 1,
            location: 3,
            recorded_by: 8,
            note: "",
        };
        assert_eq!(input.validate().unwrap().0, 1234);
        for code in ["JPY", "USD", "ZZZ"] {
            input.currency = code;
            assert!(input.validate().is_err());
        }
        input.amount = "1";
        assert!(input.validate().is_err());
        input.currency = "USD";
        input.reference = " ";
        assert!(input.validate().is_err());
    }
    #[test]
    fn payment_and_unallocated_credit_share_a_line_but_reconcile_separately() {
        let day = NaiveDate::from_ymd_opt(2026, 1, 2).unwrap();
        let entry = |owed, credit| Entry {
            day,
            recorded: day.and_hms_opt(4, 0, 0).unwrap(),
            group: "pos-register-1".into(),
            delta: Position { owed, credit },
            line: Default::default(),
        };
        let accounts = |kept| {
            Accounts::from([(
                "USD".into(),
                Account {
                    opening: Position {
                        owed: 5000,
                        credit: 0,
                    },
                    recorded: Position {
                        owed: 0,
                        credit: 1234,
                    },
                    kept,
                    entries: vec![entry(-5000, 0), entry(0, 1234)],
                },
            )])
        };
        let page = build(
            accounts(Position {
                owed: 0,
                credit: 1234,
            }),
            true,
        )
        .unwrap();
        assert_eq!(page[0].lines.len(), 1);
        assert_eq!(page[0].lines[0].amount, "-6.234");
        assert_eq!(page[0].closing_balance, "-1.234");
        assert!(matches!(
            build(
                accounts(Position {
                    owed: 100,
                    credit: 1334
                }),
                true
            ),
            Err(Error::Mismatch)
        ));
    }
}
