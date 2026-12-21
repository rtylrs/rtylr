use super::resume::Failure;
use num_bigint::BigInt;
use onion_pos_sessions::domain::{minor_units, CurrencyAmount};
use std::collections::{HashMap, HashSet};
pub use voxie_contracts::contracts::pos::orders::payments::v1::types::ProcessPaymentRequest as Payment;

pub struct Quotes {
    pub base: String,
    pub location: String,
    pub accepted: HashMap<String, Option<String>>,
    pub threshold: String,
}
#[derive(Clone)]
pub struct Rate {
    pub gap: Option<String>,
    pub value: String,
    pub server: Option<String>,
    pub flag: Option<&'static str>,
    units: BigInt,
}
pub struct Line {
    pub direction: &'static str,
    pub code: String,
    pub amount: CurrencyAmount,
    pub base: CurrencyAmount,
    pub rate: Rate,
}
pub struct Cash {
    pub code: String,
    pub rate: Rate,
    pub lines: Vec<Line>,
}
const SCALE: i64 = 10_000_000_000;
pub fn gap_percent(a: &str, b: &str) -> Option<String> {
    let n = decimal(a)?;
    let s = decimal(b).filter(|s| *s > BigInt::from(0))?;
    let diff = if n > s { n - &s } else { &s - n };
    Some(format_gap(diff, &s))
}
fn format_gap(diff: BigInt, s: &BigInt) -> String {
    let hundredths = (diff * 10000_i64 + s / 2_i64) / s;
    format!("{}.{:02}", &hundredths / 100_i64, &hundredths % 100_i64)
}
fn decimal(raw: &str) -> Option<BigInt> {
    let raw = raw.trim();
    let (whole, fraction) = raw.split_once('.').unwrap_or((raw, ""));
    if whole.is_empty()
        || whole.len() > 14
        || fraction.len() > 10
        || raw.ends_with('.')
        || !whole
            .bytes()
            .chain(fraction.bytes())
            .all(|c| c.is_ascii_digit())
    {
        return None;
    }
    format!("{whole}{fraction:0<10}").parse().ok()
}
fn supplied(raw: Option<&str>, label: &str) -> Result<Option<BigInt>, Failure> {
    let Some(raw) = raw.filter(|v| !v.trim().is_empty()) else {
        return Ok(None);
    };
    decimal(raw)
        .filter(|n| *n > BigInt::from(0))
        .map(Some)
        .ok_or_else(|| Failure::Cash(format!("{label} exchange rate")))
}
impl Quotes {
    pub fn valid_till_rate(raw: Option<&str>) -> bool {
        supplied(raw, "register").is_ok()
    }
    pub fn entry_rate(
        &self,
        code: &str,
        amount: CurrencyAmount,
        till: Option<&str>,
    ) -> Result<Option<(Rate, CurrencyAmount)>, Failure> {
        let input = supplied(till, code)?;
        if code != self.base
            && input.is_none()
            && self.accepted.get(code).and_then(Option::as_ref).is_none()
        {
            return Ok(None);
        }
        let rate = self.rate(code, input)?;
        let base = self.convert(amount, &rate)?;
        Ok(Some((rate, base)))
    }
    fn convert(&self, amount: CurrencyAmount, rate: &Rate) -> Result<CurrencyAmount, Failure> {
        let step = 10_i64.pow((3 - minor_units(&self.base)) as u32);
        let divisor = &rate.units * step;
        let rounded = (BigInt::from(amount.0) * SCALE + &divisor / 2_i64) / divisor * step;
        i64::try_from(rounded)
            .ok()
            .and_then(|value| CurrencyAmount::from_thousandths(value).ok())
            .ok_or_else(|| Failure::Cash("converted amount is out of range".into()))
    }
    fn rate(&self, code: &str, till: Option<BigInt>) -> Result<Rate, Failure> {
        let server = self.accepted.get(code).cloned().flatten();
        let mut flag = None;
        let mut gap = None;
        let (units, server) = if code == self.base {
            (BigInt::from(SCALE), None)
        } else if let Some(n) = till {
            if let Some(raw) = &server {
                let s = decimal(raw)
                    .filter(|v| *v > BigInt::from(0))
                    .ok_or(Failure::Internal)?;
                let diff = if n > s { &n - &s } else { &s - &n };
                if &diff * 100 * SCALE > &s * decimal(&self.threshold).ok_or(Failure::Internal)? {
                    gap = Some(format_gap(diff, &s));
                    flag = Some("gap")
                }
            } else {
                flag = Some("no_server_rate")
            }
            (n, server)
        } else {
            (
                server
                    .as_deref()
                    .and_then(decimal)
                    .filter(|v| *v > BigInt::from(0))
                    .ok_or_else(|| Failure::Cash(format!("no rate is known for {code}")))?,
                None,
            )
        };
        let value = format!("{}.{:010}", &units / SCALE, &units % SCALE)
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned();
        Ok(Rate {
            gap,
            units,
            value,
            server,
            flag,
        })
    }
    pub fn reconcile(&self, p: &Payment) -> Result<Cash, Failure> {
        if p.cash_tendered.is_empty() {
            return Err(Failure::Cash(
                "change was given with no cash tendered".into(),
            ));
        }
        let mut code = self.location.clone();
        let mut lines = Vec::new();
        for (direction, inputs) in [("tendered", &p.cash_tendered), ("change", &p.change_given)] {
            let mut seen = HashSet::new();
            for input in inputs {
                let c = input.currency.trim().to_uppercase();
                if c.is_empty() {
                    return Err(Failure::Cash("a cash line has no currency".into()));
                }
                let precision =
                    || Failure::Cash(format!("{c} amount has more decimals than it takes"));
                let amount = CurrencyAmount::from_float64(input.amount).map_err(|_| precision())?;
                if c != self.base && c != code && !self.accepted.contains_key(&c) {
                    return Err(Failure::Invalid(
                        "This business does not take that currency at the till",
                    ));
                }
                if !amount.fits(minor_units(&c)) {
                    return Err(precision());
                }
                let rate = self.rate(&c, supplied(input.exchange_rate.as_deref(), &c)?)?;
                if !seen.insert(c.clone()) {
                    return Err(Failure::Cash(format!("{c} {direction} is sent twice")));
                }
                if code.is_empty() {
                    code = self.base.clone()
                }
                let base = self.convert(amount, &rate)?;
                lines.push(Line {
                    direction,
                    code: c,
                    amount,
                    rate,
                    base,
                });
            }
        }
        let till = supplied(p.order_exchange_rate.as_deref(), &format!("{code} order"))?;
        let rate = if let Some(line) = lines.iter().find(|l| l.code == code) {
            if till.is_some_and(|n| n != line.rate.units) {
                return Err(Failure::Cash(format!(
                    "the order exchange rate differs from the {code} line's"
                )));
            }
            line.rate.clone()
        } else {
            self.rate(&code, till)?
        };
        Ok(Cash { code, rate, lines })
    }
}
impl Cash {
    pub fn covers(&self, drawer: f64) -> Result<(), Failure> {
        let amount = CurrencyAmount::from_float64(drawer).map_err(|_| Failure::Internal)?;
        if amount.0 <= 0 {
            return Err(Failure::Cash(
                "cash lines were sent for a sale with no cash part".into(),
            ));
        }
        // Compare unrounded fractions; rounding each currency to base cents loses small change.
        let (mut net, mut denominator) = (BigInt::from(0), BigInt::from(1));
        for l in &self.lines {
            let signed = if l.direction == "change" {
                -l.amount.0
            } else {
                l.amount.0
            };
            net = net * &l.rate.units + &denominator * signed;
            denominator *= &l.rate.units;
        }
        let step = 10_i64.pow((3 - minor_units(&self.code)) as u32);
        if net * &self.rate.units * 2_i64 < denominator * (amount.0 * 2 - step) {
            return Err(Failure::Invalid(
                "The cash less change does not cover the cash part",
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn reconcile(body: &str) -> Result<Cash, Failure> {
        Quotes {
            base: "USD".into(),
            location: "USD".into(),
            threshold: "5".into(),
            accepted: HashMap::from([("EUR".into(), Some("2".into()))]),
        }
        .reconcile(&serde_json::from_str(body).unwrap())
    }
    #[test]
    fn rate_bounds_apply_after_rounding_to_the_base_currency() {
        let mut quotes = Quotes {
            base: "KWD".into(),
            location: String::new(),
            threshold: "5".into(),
            accepted: HashMap::new(),
        };
        let paid = CurrencyAmount::parse("9999999999999.999").unwrap();
        let (_, value) = quotes
            .entry_rate("BHD", paid, Some("1"))
            .ok()
            .flatten()
            .unwrap();
        assert_eq!(value, paid);
        let (_, value) = quotes
            .entry_rate(
                "BHD",
                CurrencyAmount::parse("4.125").unwrap(),
                Some("2.500"),
            )
            .ok()
            .flatten()
            .unwrap();
        assert_eq!(value.string(), "1.650");
        quotes.base = "USD".into();
        for rate in ["1", "0.0000000001"] {
            assert!(matches!(
                quotes.entry_rate("BHD", paid, Some(rate)),
                Err(Failure::Cash(_))
            ));
        }
    }

    #[test]
    fn coverage_compares_exact_change_with_half_a_cent_of_slack() {
        let cash=reconcile(r#"{"cash_tendered":[{"currency":"eur","amount":20.01}],"change_given":[{"currency":"USD","amount":1}]}"#).ok().unwrap();
        assert_eq!(cash.lines[0].base.format(2), "10.01");
        assert!(cash.covers(9.01).is_ok());
        assert!(cash.covers(9.02).is_err());
        assert!(cash.covers(0.0).is_err());
    }
    #[test]
    fn till_rates_flag_gaps_and_reject_duplicates_and_extra_precision() {
        let cash = reconcile(
            r#"{"cash_tendered":[{"currency":"EUR","amount":20,"exchange_rate":"2.200"}]}"#,
        )
        .ok()
        .unwrap();
        assert_eq!(cash.lines[0].rate.flag, Some("gap"));
        assert_eq!(cash.lines[0].rate.gap.as_deref(), Some("10.00"));
        assert_eq!(cash.lines[0].rate.value, "2.2");
        for body in [
            r#"{"cash_tendered":[{"currency":"USD","amount":1},{"currency":" usd ","amount":2}]}"#,
            r#"{"cash_tendered":[{"currency":"USD","amount":0.001}]}"#,
            r#"{"cash_tendered":[{"currency":"CAD","amount":1}]}"#,
            r#"{"change_given":[{"currency":"USD","amount":1}]}"#,
            r#"{"cash_tendered":[{"currency":"USD","amount":1}],"order_exchange_rate":"2"}"#,
        ] {
            assert!(reconcile(body).is_err())
        }
    }
}
