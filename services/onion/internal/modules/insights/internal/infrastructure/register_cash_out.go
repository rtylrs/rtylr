package infrastructure

import (
	"context"
	"sort"
	"strconv"
	"strings"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/modules/insights/internal/domain"
	"github.com/voxire/onion/internal/platform/currency"
)

func (r *Repository) ListRegisterLocations(ctx context.Context, businessID int64, limit, offset int32) ([]domain.RegisterLocation, int64, error) {
	if r.sources.RegisterLocations == nil {
		return nil, 0, domain.ErrRegisterSourceMissing
	}
	rows, total, err := r.sources.RegisterLocations.InsightsListLocations(ctx, businessID, limit, offset)
	if err != nil {
		return nil, 0, err
	}
	out := make([]domain.RegisterLocation, 0, len(rows))
	for _, row := range rows {
		out = append(out, domain.RegisterLocation{
			ID:       row.ID,
			Name:     row.Name,
			IsActive: row.IsActive,
			Currency: row.Currency,
		})
	}
	return out, total, nil
}

func (r *Repository) GetRegisterCashOutReport(ctx context.Context, businessID int64, query domain.CashOutQuery) (domain.CashOutReport, error) {
	if r.sources.RegisterCash == nil {
		return domain.CashOutReport{}, domain.ErrRegisterSourceMissing
	}
	if query.LocationID != nil && *query.LocationID > 0 {
		if r.sources.RegisterLocations == nil {
			return domain.CashOutReport{}, domain.ErrRegisterSourceMissing
		}
		exists, err := r.sources.RegisterLocations.InsightsLocationExists(ctx, businessID, *query.LocationID)
		if err != nil {
			return domain.CashOutReport{}, err
		}
		if !exists {
			return domain.CashOutReport{}, domain.ErrRegisterLocationNotFound
		}
	}

	baseCurrency, timezone := "USD", "UTC"
	if r.sources.Business != nil {
		c, tz, err := r.sources.Business.ReportingPreferences(ctx, businessID)
		if err != nil {
			return domain.CashOutReport{}, err
		}
		if normalized := currency.Normalize(c); normalized != "" {
			baseCurrency = normalized
		}
		if trimmed := strings.TrimSpace(tz); trimmed != "" {
			timezone = trimmed
		}
	}

	fromDate, toDate, startUTC, endUTC, resolvedTZ, err := domain.ResolveReportDateRange(
		query.From,
		query.To,
		timezone,
		nowFn(),
	)
	if err != nil {
		return domain.CashOutReport{}, err
	}

	contractGroupBy := poscontract.RegisterCashOutGroupBy(query.GroupBy)
	buckets, err := r.sources.RegisterCash.InsightsCashOutBuckets(ctx, businessID, startUTC, endUTC, query.LocationID, contractGroupBy)
	if err != nil {
		return domain.CashOutReport{}, err
	}

	names, err := r.resolveCashOutGroupNames(ctx, businessID, query.GroupBy, buckets)
	if err != nil {
		return domain.CashOutReport{}, err
	}

	type groupAcc struct {
		key             string
		label           string
		isUnassigned    bool
		entryCount      int64
		missingBase     int64
		totalsByCurr    map[string]currency.Amount
		baseTotalsByCur map[string]currency.Amount
	}

	overallTotals := make(map[string]currency.Amount)
	overallBaseTotals := make(map[string]currency.Amount)
	var overallEntries, overallMissingBase int64

	groupsByKey := make(map[string]*groupAcc)
	for _, b := range buckets {
		curr := b.Currency
		if curr == "" {
			curr = baseCurrency
		}
		overallEntries += b.EntryCount
		overallMissingBase += b.MissingBaseAmountCount
		overallTotals[curr] += b.Amount
		if b.BaseAmountCount > 0 {
			bc := b.BaseCurrency
			if bc == "" {
				bc = baseCurrency
			}
			overallBaseTotals[bc] += b.BaseAmount
		}

		key, label, unassigned := resolveCashOutGroupIdentity(query.GroupBy, b, names)
		acc, ok := groupsByKey[key]
		if !ok {
			acc = &groupAcc{
				key:             key,
				label:           label,
				isUnassigned:    unassigned,
				totalsByCurr:    make(map[string]currency.Amount),
				baseTotalsByCur: make(map[string]currency.Amount),
			}
			groupsByKey[key] = acc
		}
		acc.entryCount += b.EntryCount
		acc.missingBase += b.MissingBaseAmountCount
		acc.totalsByCurr[curr] += b.Amount
		if b.BaseAmountCount > 0 {
			bc := b.BaseCurrency
			if bc == "" {
				bc = baseCurrency
			}
			acc.baseTotalsByCur[bc] += b.BaseAmount
		}
	}

	allGroups := make([]domain.CashOutGroup, 0, len(groupsByKey))
	for _, acc := range groupsByKey {
		allGroups = append(allGroups, domain.CashOutGroup{
			Key:                    acc.key,
			Label:                  acc.label,
			IsUnassigned:           acc.isUnassigned,
			EntryCount:             acc.entryCount,
			Totals:                 sortedCurrencyTotals(acc.totalsByCurr),
			BaseTotals:             sortedCurrencyTotals(acc.baseTotalsByCur),
			MissingBaseAmountCount: acc.missingBase,
		})
	}

	sort.Slice(allGroups, func(i, j int) bool {
		bi, hasI := baseAmountForCurrency(allGroups[i].BaseTotals, baseCurrency)
		bj, hasJ := baseAmountForCurrency(allGroups[j].BaseTotals, baseCurrency)
		if hasI != hasJ {
			return hasI
		}
		if hasI && bi != bj {
			return bi > bj
		}
		if allGroups[i].EntryCount != allGroups[j].EntryCount {
			return allGroups[i].EntryCount > allGroups[j].EntryCount
		}
		if allGroups[i].IsUnassigned != allGroups[j].IsUnassigned {
			return !allGroups[i].IsUnassigned
		}
		li, lj := strings.ToLower(allGroups[i].Label), strings.ToLower(allGroups[j].Label)
		if li != lj {
			return li < lj
		}
		return allGroups[i].Key < allGroups[j].Key
	})

	totalGroups := int64(len(allGroups))
	page := query.Page
	if page <= 0 {
		page = 1
	}
	limit := query.Limit
	if limit <= 0 {
		limit = 20
	}
	if limit > 100 {
		limit = 100
	}
	start64 := int64(page-1) * int64(limit)
	var paged []domain.CashOutGroup
	if start64 >= 0 && start64 < int64(len(allGroups)) {
		start := int(start64)
		end64 := start64 + int64(limit)
		if end64 > int64(len(allGroups)) {
			end64 = int64(len(allGroups))
		}
		paged = allGroups[start:int(end64)]
	} else {
		paged = []domain.CashOutGroup{}
	}

	return domain.CashOutReport{
		From:                   fromDate,
		To:                     toDate,
		Timezone:               resolvedTZ,
		GroupBy:                query.GroupBy,
		EntryCount:             overallEntries,
		Totals:                 sortedCurrencyTotals(overallTotals),
		BaseTotals:             sortedCurrencyTotals(overallBaseTotals),
		MissingBaseAmountCount: overallMissingBase,
		Groups:                 paged,
		TotalGroups:            totalGroups,
		Page:                   page,
		Limit:                  limit,
	}, nil
}

func (r *Repository) resolveCashOutGroupNames(
	ctx context.Context,
	businessID int64,
	groupBy domain.RegisterCashOutGroupBy,
	buckets []poscontract.RegisterCashOutBucket,
) (map[int64]string, error) {
	if groupBy != domain.RegisterCashOutGroupByCategory && groupBy != domain.RegisterCashOutGroupBySupplier {
		return nil, nil
	}
	ids := make([]int64, 0, len(buckets))
	for _, b := range buckets {
		if b.GroupID > 0 {
			ids = append(ids, b.GroupID)
		}
	}
	if len(ids) == 0 {
		return map[int64]string{}, nil
	}
	if groupBy == domain.RegisterCashOutGroupByCategory {
		if r.sources.ExpenseCategories == nil {
			return map[int64]string{}, nil
		}
		return r.sources.ExpenseCategories.InsightsExpenseCategoryNames(ctx, businessID, ids)
	}
	if r.sources.Suppliers == nil {
		return map[int64]string{}, nil
	}
	return r.sources.Suppliers.InsightsSupplierNames(ctx, businessID, ids)
}

func resolveCashOutGroupIdentity(
	groupBy domain.RegisterCashOutGroupBy,
	b poscontract.RegisterCashOutBucket,
	names map[int64]string,
) (key, label string, isUnassigned bool) {
	switch groupBy {
	case domain.RegisterCashOutGroupByType:
		if b.GroupKey == "" {
			return "unknown", "", true
		}
		return b.GroupKey, b.GroupKey, false
	case domain.RegisterCashOutGroupByLocation:
		if b.GroupID <= 0 || b.LocationName == "" {
			return "0", "", true
		}
		return strconv.FormatInt(b.GroupID, 10), b.LocationName, false
	case domain.RegisterCashOutGroupByCategory, domain.RegisterCashOutGroupBySupplier:
		if b.GroupID <= 0 {
			return "0", "", true
		}
		name := strings.TrimSpace(names[b.GroupID])
		if name == "" {
			return "0", "", true
		}
		return strconv.FormatInt(b.GroupID, 10), name, false
	default:
		return "0", "", true
	}
}

func sortedCurrencyTotals(totals map[string]currency.Amount) []domain.CurrencyTotal {
	if len(totals) == 0 {
		return []domain.CurrencyTotal{}
	}
	codes := make([]string, 0, len(totals))
	for code := range totals {
		codes = append(codes, code)
	}
	sort.Strings(codes)
	out := make([]domain.CurrencyTotal, 0, len(codes))
	for _, code := range codes {
		minorUnits := 2
		if c, ok := currency.Lookup(code); ok {
			minorUnits = c.MinorUnits
		}
		out = append(out, domain.CurrencyTotal{
			Currency:   code,
			Amount:     totals[code],
			MinorUnits: minorUnits,
		})
	}
	return out
}

func baseAmountForCurrency(totals []domain.CurrencyTotal, code string) (currency.Amount, bool) {
	for _, t := range totals {
		if t.Currency == code {
			return t.Amount, true
		}
	}
	return 0, false
}
