use super::{ApiGateway, Caller, Param, ReadTool, MAX_MODEL_OUTPUT_BYTES};
use onion_pos_sessions::domain::{is_cash_currency, minor_units, CurrencyAmount};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use voxie_contracts::contracts::pos::cash::v1::types::ListCashMovementsResponse;

pub(crate) const PATH: &str = "/pos/cash/v1/movements";
pub(crate) const TOOL: ReadTool = ReadTool {
    name: "pos.list_cash_movements",
    description: "Fresh visible Register movements grouped by supplier, branch, type, method, direction, review status and currency. Ask for the till session ID if missing. Do not use day totals or historical replies.",
    path: PATH,
    params: &[Param {
        name: "session_id",
        kind: "string",
        description: "Exact positive decimal till session ID in the current question.",
        choices: &[],
        required: true,
    }],
};

pub(super) fn uri(input: &Map<String, Value>) -> Result<String, String> {
    let invalid = "Supply only the exact positive till session ID.";
    if input.len() != 1 {
        return Err(invalid.into());
    }
    let raw = input.get("session_id").ok_or(invalid)?;
    let id = match raw {
        Value::Number(n) => n.as_i64(),
        Value::String(s) if s.bytes().all(|b| b.is_ascii_digit()) => s.parse().ok(),
        _ => None,
    }
    .filter(|n| *n > 0)
    .ok_or(invalid)?;
    Ok(format!("{PATH}?session_id={id}"))
}

pub(crate) async fn read(
    gateway: &ApiGateway,
    caller: &Caller,
    uri: &str,
    business: i64,
    question: &str,
) -> Result<Value, String> {
    let id = uri
        .split_once('=')
        .and_then(|(_, raw)| raw.parse::<i64>().ok())
        .ok_or("Invalid till session ID.")?;
    if !names_only_session(question, id) {
        return Err("Ask the person for the till session ID in this question.".into());
    }
    let data = gateway.read(caller, uri).await?;
    summarize(data, business, id)
}

/// What may stand between the word for a session and its ID.
const ID_WORDS: [&str; 9] = [
    "id", "number", "no.", "no", "رقم", "numéro", "numero", "n°", "nº",
];

/// What may join a second ID to the first, as in "session 1 and 2".
const JOINERS: [&str; 10] = ["and", "or", "to", "et", "ou", "à", "و", "أو", "إلى", "الى"];

/// Whether the question names this session and no other. A number counts only
/// after a word for a session, or directly after another session's ID.
fn names_only_session(question: &str, id: i64) -> bool {
    let question: String = question
        .to_lowercase()
        .chars()
        .map(|c| match c {
            '٠'..='٩' => char::from(b'0' + (c as u32 - '٠' as u32) as u8),
            '۰'..='۹' => char::from(b'0' + (c as u32 - '۰' as u32) as u8),
            _ => c,
        })
        .collect();
    let question = question
        .replace("جلسة", "session")
        .replace("جلسه", "session");
    let mut named = false;
    for mut rest in question.split("session").skip(1) {
        rest = strip(rest, &[' ', ':', '#'], &ID_WORDS);
        while let Some((digits, after)) = leading_digits(rest) {
            if digits.parse() != Ok(id) {
                return false;
            }
            named = true;
            let joined = strip(after, &[' ', ',', '،', '&', '+', '/', '-', '.'], &JOINERS);
            rest = strip(joined, &[' ', ':', '#'], &ID_WORDS);
        }
    }
    named
}

/// Drops the marks around one optional word at the start.
fn strip<'a>(text: &'a str, marks: &[char], words: &[&str]) -> &'a str {
    let text = text.trim_start_matches(marks);
    words
        .iter()
        .find_map(|word| text.strip_prefix(word))
        .unwrap_or(text)
        .trim_start_matches(marks)
}

fn leading_digits(text: &str) -> Option<(&str, &str)> {
    let end = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    (end > 0).then(|| text.split_at(end))
}

const INVALID: &str = "The session movements could not be verified. Do not report a total.";

fn summarize(data: Value, business: i64, session: i64) -> Result<Value, String> {
    let rows: ListCashMovementsResponse = serde_json::from_value(data).map_err(|_| INVALID)?;
    // The authorized POS read stops at 200 after applying location scope, without a cursor.
    if rows.movements.len() >= 200 {
        return Err(
            "The session reached the movement limit. No complete total is available.".into(),
        );
    }
    if rows.movements.is_empty() {
        return Err("No visible movements for this session. Do not infer a zero balance.".into());
    }
    // A void row says whose money it took back: a manager's rejection leaves the
    // entry marked as rejected, not as voided.
    let taken_back: BTreeSet<i64> = rows
        .movements
        .iter()
        .filter_map(|row| row.void_of_id)
        .collect();
    let mut groups = BTreeMap::new();
    for row in rows.movements {
        let code = row.currency.trim().to_ascii_uppercase();
        if row.business_id != business
            || row.session_id != session
            || !is_cash_currency(&code)
            || row.minor_units != minor_units(&code)
            || row.r#type.is_empty()
        {
            return Err(INVALID.into());
        }
        if row.r#type == "void" || row.review_status == "voided" || taken_back.contains(&row.id) {
            continue;
        }
        let amount = CurrencyAmount::from_float64(row.amount).map_err(|_| INVALID)?;
        if !amount.fits(row.minor_units) {
            return Err(INVALID.into());
        }
        let key = (
            row.branch_id,
            row.supplier_id,
            row.supplier_name,
            row.r#type,
            row.payment_method,
            row.from_place,
            row.to_place,
            row.review_status,
            code,
        );
        let (sum, count) = groups.entry(key).or_insert((0_i64, 0));
        *sum = sum.checked_add(amount.0).ok_or(INVALID)?;
        *count += 1;
    }
    let mut totals = Vec::new();
    for ((branch, supplier, name, kind, method, from, to, review, code), (sum, count)) in groups {
        let amount = CurrencyAmount::from_thousandths(sum).map_err(|_| INVALID)?;
        totals.push(json!({
            "branch_id":branch.to_string(), "supplier_id":supplier.map(|id| id.to_string()),
            "supplier_name":name, "type":kind, "payment_method":method,
            "from":from, "to":to, "review_status":review, "currency":code,
            "amount":amount.format(minor_units(&code)), "count":count,
        }));
    }
    let result = json!({"session_id":session.to_string(), "visible_nonvoid_groups":totals});
    if result.to_string().len() > MAX_MODEL_OUTPUT_BYTES {
        return Err("Too many movement groups to report a complete total.".into());
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        http::{HeaderMap, StatusCode, Uri},
        routing::get,
        Json, Router,
    };
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };
    use voxie_contracts::contracts::pos::cash::v1::types::CashMovement;

    fn movement(code: &str, amount: f64) -> CashMovement {
        CashMovement {
            id: 1,
            business_id: 7,
            session_id: 100_001,
            branch_id: 4,
            currency: code.into(),
            minor_units: minor_units(code),
            amount,
            r#type: "expense".into(),
            payment_method: "cash".into(),
            from_place: Some("drawer".into()),
            to_place: Some("outside".into()),
            supplier_name: Some("Fixture Supplies".into()),
            supplier_id: Some(13),
            attachment_url: Some("private-photo".into()),
            note: Some("private-note".into()),
            review_status: "pending".into(),
            ..Default::default()
        }
    }

    fn response(movements: Vec<CashMovement>) -> Value {
        serde_json::to_value(ListCashMovementsResponse { movements }).unwrap()
    }

    #[track_caller]
    fn check(accepted: bool, questions: &[&str]) {
        let wrong: Vec<_> = questions
            .iter()
            .filter(|question| names_only_session(question, 100_001) != accepted)
            .collect();
        assert!(wrong.is_empty(), "accepted should be {accepted}: {wrong:?}");
    }

    #[test]
    fn reads_arabic_and_persian_digits() {
        check(true, &["session ١٠٠٠٠١", "Session #۱۰۰۰۰۱?"]);
        check(false, &["session ١٠٠٠٠٢", "session ۱۰۰۰۰۱۰"]);
    }

    #[test]
    fn accepts_the_arabic_word_for_session() {
        check(
            true,
            &[
                "كم دفعنا للموردين في الجلسة 100001؟",
                "كم دفعنا للموردين في الجلسة ١٠٠٠٠١؟",
                "جلسة #100001",
                "جلسة: 100001",
                "الجلسه 100001",
            ],
        );
        check(false, &["كم دفعنا للموردين في الجلسة 100002؟"]);
    }

    #[test]
    fn accepts_a_word_for_number_before_the_id() {
        check(
            true,
            &[
                "session id 100001",
                "session number 100001",
                "Session Number: #100001",
                "session no. 100001",
                "session no 100001",
                "الجلسة رقم 100001",
                "الجلسة رقم ١٠٠٠٠١",
                "Combien a été payé dans la session numéro 100001 ?",
                "session numero 100001",
                "session n° 100001",
                "Session N° 100001",
                "session nº 100001",
            ],
        );
        check(
            false,
            &[
                "session number 100002",
                "session number of orders 100001",
                "الجلسة رقم 100002",
                "session numéro 100002",
            ],
        );
    }

    #[test]
    fn refuses_a_number_without_a_word_for_a_session() {
        check(
            false,
            &[
                "",
                "100001",
                "١٠٠٠٠١",
                " # 100001 ",
                "paid 100001 yesterday?",
                "دفعنا 100001 أمس؟",
                "order number 100001",
                "الطلب رقم 100001",
                "Which session paid the supplier 100001?",
            ],
        );
    }

    #[test]
    fn refuses_two_sessions() {
        check(
            false,
            &[
                "session 100001 and session 100002",
                "session 100002 and session 100001",
                "session 100001 and session number 100002",
                "session 100001 and 100002",
                "session 100001, 100002",
                "session 100001 to #100005",
                "session 100001-100005",
                "session 100001 et 100002",
                "session numéro 100001 ou numéro 100002",
                "الجلسة 100001 والجلسة 100002",
                "الجلسة 100001 و100002",
                "الجلسة ١٠٠٠٠١ أو رقم ١٠٠٠٠٢",
                "session 100001 والجلسة ١٠٠٠٠٢",
            ],
        );
        check(
            true,
            &[
                "session 100001 and session 100001",
                "session 100001, and the 2 suppliers in it?",
                "الجلسة 100001 ولمن دفعنا؟",
            ],
        );
    }

    #[test]
    fn never_clamps_ids_or_accepts_another_scope() {
        for input in [
            json!({}),
            json!({"session_id":0}),
            json!({"session_id":-1}),
            json!({"session_id":"1&business_id=3"}),
            json!({"session_id":"9223372036854775808"}),
            json!({"session_id":1,"branch_id":4}),
            json!({"session_id":1,"page":2}),
        ] {
            assert!(TOOL.uri(input.as_object().unwrap()).is_err());
        }
        let path = TOOL
            .uri(
                json!({"session_id":"9007199254740993"})
                    .as_object()
                    .unwrap(),
            )
            .unwrap();
        assert_eq!(path, "/pos/cash/v1/movements?session_id=9007199254740993");
    }

    #[test]
    fn keeps_original_units_and_excludes_voids_and_private_fields() {
        let mut undone = movement("USD", 50.0);
        undone.review_status = "voided".into();
        let mut reversal = movement("USD", 50.0);
        reversal.r#type = "void".into();
        let mut second = movement("USD", 0.2);
        second.id = 2;
        // A manager rejected this one, and its money went back.
        let mut rejected = movement("USD", 70.0);
        rejected.id = 3;
        rejected.review_status = "rejected".into();
        let mut taken_back = movement("USD", 70.0);
        taken_back.r#type = "void".into();
        taken_back.void_of_id = Some(3);
        let result = summarize(
            response(vec![
                movement("USD", 0.1),
                second,
                movement("KWD", 3.125),
                movement("JPY", 12.0),
                undone,
                reversal,
                rejected,
                taken_back,
            ]),
            7,
            100_001,
        )
        .unwrap();
        let groups = result["visible_nonvoid_groups"].as_array().unwrap();
        assert_eq!(groups.len(), 3);
        for (code, amount) in [("USD", "0.30"), ("KWD", "3.125"), ("JPY", "12")] {
            let row = groups.iter().find(|g| g["currency"] == code).unwrap();
            assert_eq!(row["amount"], amount);
        }
        assert!(!result.to_string().contains("private-"));
    }

    #[test]
    fn refuses_incomplete_or_mismatched_reads() {
        let row = movement("USD", 1.0);
        assert!(summarize(response(vec![row.clone(); 200]), 7, 100_001).is_err());
        assert!(summarize(response(vec![]), 7, 100_001).is_err());
        assert!(summarize(response(vec![row.clone()]), 8, 100_001).is_err());
        assert!(summarize(response(vec![row]), 7, 10).is_err());
        assert!(summarize(response(vec![movement("USD", 1.001)]), 7, 100_001).is_err());
    }

    #[tokio::test]
    async fn reauthorizes_each_read_and_requires_the_current_question() {
        let gateway = ApiGateway::default();
        let hits = Arc::new(AtomicUsize::new(0));
        let counter = hits.clone();
        gateway.connect(Router::new().route(
            PATH,
            get(move |headers: HeaderMap, uri: Uri| {
                let count = counter.fetch_add(1, Ordering::SeqCst);
                async move {
                    assert_eq!(uri.query(), Some("session_id=100001"));
                    if headers["authorization"] != "Bearer fixture" || count > 0 {
                        return Err(StatusCode::FORBIDDEN);
                    }
                    Ok(Json(response(vec![movement("USD", 10.0)])))
                }
            }),
        ));
        let mut headers = HeaderMap::new();
        headers.insert("authorization", "Bearer fixture".parse().unwrap());
        let caller = Caller::new(&headers, None);
        let path = uri(json!({"session_id":100001}).as_object().unwrap()).unwrap();
        assert!(read(&gateway, &caller, &path, 7, "paid 100001 yesterday?")
            .await
            .is_err());
        assert!(read(&gateway, &caller, &path, 7, "session 1000010")
            .await
            .is_err());
        assert_eq!(hits.load(Ordering::SeqCst), 0);
        let ask = || read(&gateway, &caller, &path, 7, "Till session #100001?");
        assert!(ask().await.is_ok());
        assert!(ask().await.unwrap_err().contains("permission"));
        assert_eq!(hits.load(Ordering::SeqCst), 2);
    }
}
