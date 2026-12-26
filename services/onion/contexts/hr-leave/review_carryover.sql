-- Read-only MySQL 8 review. Bind one authorized business ID and the incoming year.
-- Check both years against the grant history before correcting a balance.
-- A positive month alone cannot establish whether carryover was already credited.
WITH scope AS (
    SELECT CAST(? AS SIGNED) AS business_id, CAST(? AS SIGNED) AS target_year
), balances AS (
    SELECT b.employee_id, b.leave_type_id,
           COUNT(CASE WHEN b.year = s.target_year - 1 THEN 1 END) AS previous_rows,
           COUNT(CASE WHEN b.year = s.target_year THEN 1 END) AS target_rows,
           COUNT(CASE WHEN b.year = s.target_year AND b.carryover_applied IS NULL
                       AND b.last_accrual_month > 0 THEN 1 END) AS unknown_grants
    FROM scope s
    JOIN hr_leave_balances b ON b.business_id = s.business_id
        AND b.year IN (s.target_year - 1, s.target_year)
    JOIN hr_leave_types t ON t.business_id = b.business_id AND t.id = b.leave_type_id
    WHERE t.is_active = TRUE
    GROUP BY b.employee_id, b.leave_type_id
)
SELECT employee_id, leave_type_id, previous_rows, target_rows, unknown_grants
FROM balances
WHERE previous_rows > 1 OR target_rows > 1 OR unknown_grants > 0
ORDER BY employee_id, leave_type_id
