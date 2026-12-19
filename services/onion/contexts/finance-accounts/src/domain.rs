use crate::wire::ChartOfAccountsNode as Node;
use onion_platform::money::{format_cents, from_string};
use std::collections::HashMap;
pub mod feeds;
pub fn bank_input(
    f: crate::bank::CreateBankAccountRequest,
) -> Result<(crate::bank::BankAccount, i64), String> {
    let cents = from_string(&f.balance.unwrap_or_default().to_string()).ok_or("invalid balance")?;
    let name = f.name.trim();
    if name.is_empty() {
        return Err("name is required".into());
    }
    if cents < 0 {
        return Err("balance must not be negative".into());
    }
    let kind = f.account_type.trim();
    if !matches!(
        kind,
        "" | "checking" | "savings" | "credit" | "cash" | "loan" | "other"
    ) {
        return Err(format!("invalid account_type {kind:?}"));
    }
    let last = f.last_four.trim();
    if !last.is_empty() && (last.len() != 4 || !last.bytes().all(|c| c.is_ascii_digit())) {
        return Err("last_four must be 4 digits".into());
    }
    Ok((
        crate::bank::BankAccount {
            name: name.into(),
            bank_name: f.bank_name.trim().into(),
            account_type: kind.into(),
            last_four: last.into(),
            currency: f.currency.trim().to_uppercase(),
            balance: cents as f64 / 100.,
            is_primary: f.is_primary,
            ..Default::default()
        },
        cents,
    ))
}
pub struct Posting {
    pub account: i64,
    pub debit: i64,
    pub credit: i64,
}
pub fn validate(lines: &[crate::journal::JournalLine]) -> Result<Vec<Posting>, String> {
    if lines.len() < 2 {
        return Err("a journal entry must have at least two lines".into());
    }
    let mut postings = Vec::with_capacity(lines.len());
    let (mut debit, mut credit) = (0i64, 0i64);
    for (i, l) in lines.iter().enumerate() {
        let fail = |msg: &str| format!("line[{i}]: {msg}");
        if l.account_id <= 0 {
            return Err(fail("account_id must be positive"));
        }
        if l.debit < 0. {
            return Err(fail("debit must not be negative"));
        }
        if l.credit < 0. {
            return Err(fail("credit must not be negative"));
        }
        if l.debit == 0. && l.credit == 0. {
            return Err(fail("at least one of debit or credit must be non-zero"));
        }
        if l.debit > 0. && l.credit > 0. {
            return Err(fail("a journal line cannot have both debit and credit"));
        }
        let d = from_string(&l.debit.to_string())
            .ok_or_else(|| fail("debit: invalid monetary amount"))?;
        let c = from_string(&l.credit.to_string())
            .ok_or_else(|| fail("credit: invalid monetary amount"))?;
        debit = debit
            .checked_add(d)
            .ok_or_else(|| fail("debit: invalid monetary amount"))?;
        credit = credit
            .checked_add(c)
            .ok_or_else(|| fail("credit: invalid monetary amount"))?;
        postings.push(Posting {
            account: l.account_id,
            debit: d,
            credit: c,
        })
    }
    if debit != credit {
        return Err(format!(
            "journal entry is not balanced: total_debit={} total_credit={}",
            format_cents(debit),
            format_cents(credit)
        ));
    }
    Ok(postings)
}
pub fn tree(rows: Vec<(Node, i64)>) -> Vec<Node> {
    let mut children: HashMap<i64, Vec<i64>> = HashMap::new();
    let mut nodes = rows
        .iter()
        .map(|(n, _)| (n.id, n.clone()))
        .collect::<HashMap<_, _>>();
    for (node, parent) in rows {
        children
            .entry(if nodes.contains_key(&parent) {
                parent
            } else {
                0
            })
            .or_default()
            .push(node.id);
    }
    fn build(
        parent: i64,
        nodes: &mut HashMap<i64, Node>,
        children: &mut HashMap<i64, Vec<i64>>,
    ) -> Vec<Node> {
        children
            .remove(&parent)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|id| {
                let mut node = nodes.remove(&id)?;
                node.children = build(id, nodes, children);
                Some(node)
            })
            .collect()
    }
    build(0, &mut nodes, &mut children)
}
pub fn current(kind: &str, opening: f64, net: f64) -> f64 {
    if matches!(kind, "asset" | "expense") {
        opening + net
    } else {
        opening - net
    }
}
