WITH invoices AS (
    SELECT i.id, i.business_id, i.invoice_number, i.issue_date, i.created_at,
           COALESCE(i.currency,'USD') AS code, i.status,
           IF(i.source_type='pos_order',i.source_id,NULL) AS order_id,
           CASE WHEN i.status IN ('sent','viewed','partial','overdue') THEN COALESCE(i.total,0)
                ELSE COALESCE((SELECT SUM(p.amount) FROM finance_payments p
                               WHERE p.business_id=i.business_id AND p.invoice_id=i.id),0) END AS charged,
           IF(i.status IN ('sent','viewed','partial','overdue'),COALESCE(i.amount_due,0),0) AS due
    FROM finance_invoices i
    WHERE i.business_id=? AND i.customer_id=? AND i.status<>'draft'
), payments AS (
    SELECT p.id,p.reference,p.method,p.payment_date,p.amount,p.created_at,i.code,i.invoice_number
    FROM finance_payments p JOIN invoices i ON i.id=p.invoice_id AND i.business_id=p.business_id
), credits AS (
    SELECT t.id,t.type,t.currency AS code,t.amount,t.client_ref,t.created_at,
           COALESCE(m.occurred_at,t.created_at) AS happened,m.type AS movement,m.payment_method,
           o.order_number
    FROM pos_store_credit_transactions t
    LEFT JOIN pos_cash_movements m ON m.business_id=t.business_id AND m.id=t.register_entry_id
    LEFT JOIN pos_orders o ON o.business_id=t.business_id AND o.id=t.order_id
    WHERE t.business_id=? AND t.customer_id=?
), totals AS (
    SELECT code, SUM(IF(issue_date<?,charged,0)) AS opening, SUM(charged) AS recorded,
           SUM(due) AS kept, 0 AS credit FROM invoices GROUP BY code
    UNION ALL
    SELECT code,-SUM(IF(payment_date<?,amount,0)),-SUM(amount),0,0 FROM payments GROUP BY code
    UNION ALL
    SELECT code,SUM(IF(happened<?,amount,0)),SUM(amount),0,1 FROM credits GROUP BY code
    UNION ALL
    (SELECT currency,0,0,balance,1 FROM pos_store_credit
     WHERE business_id=? AND customer_id=? ORDER BY currency LIMIT 50)
), entries AS (
    (SELECT 1 AS src,i.id,i.code,i.issue_date AS day_of,i.created_at AS recorded_at,
            IF(COALESCE(o.order_number,'')='','invoice','order') AS kind,
            COALESCE(NULLIF(o.order_number,''),i.invoice_number) AS num,
            i.status IN ('cancelled','void') AS cancelled,'' AS method,'' AS ref,i.charged AS delta
     FROM invoices i LEFT JOIN pos_orders o ON o.business_id=i.business_id AND o.id=i.order_id
     WHERE i.issue_date BETWEEN ? AND ? AND i.charged<>0 ORDER BY i.issue_date,i.id LIMIT 501)
    UNION ALL
    (SELECT 2,id,code,payment_date,created_at,'payment',invoice_number,0,method,reference,-amount
     FROM payments WHERE payment_date BETWEEN ? AND ? ORDER BY payment_date,id LIMIT 501)
    UNION ALL
    (SELECT 3,id,code,DATE(happened),created_at,
            CASE WHEN type='deposit' AND movement='customer_payment' THEN 'payment'
                 WHEN type='deposit' THEN 'deposit' WHEN type='redeem' THEN 'credit_used'
                 WHEN type='reversal' THEN 'reversal' ELSE 'credit_change' END,
            order_number,0,payment_method,IF(type='deposit' AND movement='customer_payment',client_ref,''),amount
     FROM credits WHERE happened>=? AND happened<? ORDER BY happened,id LIMIT 501)
)
SELECT CAST(0 AS SIGNED) AS src,code,CAST(CAST(opening AS DECIMAL(19,3)) AS CHAR) AS opening,CAST(CAST(recorded AS DECIMAL(19,3)) AS CHAR) AS recorded,
       CAST(CAST(kept AS DECIMAL(19,3)) AS CHAR) AS kept,CAST(credit AS SIGNED) AS credit,
       NULL AS day_of,NULL AS recorded_at,NULL AS kind,NULL AS num,NULL AS cancelled,
       NULL AS method,NULL AS ref,NULL AS delta,NULL AS entry_id
FROM totals
UNION ALL
SELECT CAST(src AS SIGNED),code,NULL,NULL,NULL,NULL,CAST(day_of AS DATE),CAST(recorded_at AS DATETIME),kind,num,CAST(cancelled AS SIGNED),method,ref,CAST(CAST(delta AS DECIMAL(19,3)) AS CHAR),id
FROM entries ORDER BY src,day_of,entry_id
