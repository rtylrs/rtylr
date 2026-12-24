-- A business whose only tax rate is active but not its default gets that rate
-- as its default, so its new invoice lines start with it instead of 0%.
-- Finance settings read only an active default, and until the Tax page could
-- mark one, no business added since the canonical tax migration had one.
--
-- A business with two or more rates, or one that already has a default, is
-- left to choose on the Tax page. Safe to rerun: a rate made the default no
-- longer matches. Each statement reads finance_tax_config once, so it also
-- runs where the table is a temporary one.
DROP TEMPORARY TABLE IF EXISTS zz_finance_tax_single_default;

CREATE TEMPORARY TABLE zz_finance_tax_single_default AS
SELECT MIN(id) AS id
FROM finance_tax_config
WHERE business_id <> 0
GROUP BY business_id
HAVING COUNT(*) = 1
   AND SUM(COALESCE(is_default, FALSE)) = 0
   AND SUM(COALESCE(is_active, TRUE)) = 1;

UPDATE finance_tax_config
SET is_default = TRUE
WHERE id IN (SELECT id FROM zz_finance_tax_single_default);

DROP TEMPORARY TABLE zz_finance_tax_single_default;
