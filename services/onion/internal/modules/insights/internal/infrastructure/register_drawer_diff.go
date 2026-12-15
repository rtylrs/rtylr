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

func (r *Repository) GetRegisterDrawerDifferencesReport(
	ctx context.Context,
	businessID int64,
	query domain.DrawerDifferencesQuery,
) (domain.DrawerDifferencesReport, error) {
	if r.sources.RegisterSessions == nil {
		return domain.DrawerDifferencesReport{}, domain.ErrRegisterSourceMissing
	}
	if query.LocationID != nil && *query.LocationID > 0 {
		if r.sources.RegisterLocations == nil {
			return domain.DrawerDifferencesReport{}, domain.ErrRegisterSourceMissing
		}
		exists, err := r.sources.RegisterLocations.InsightsLocationExists(ctx, businessID, *query.LocationID)
		if err != nil {
			return domain.DrawerDifferencesReport{}, err
		}
		if !exists {
			return domain.DrawerDifferencesReport{}, domain.ErrRegisterLocationNotFound
		}
	}

	baseCurrency, timezone := "USD", "UTC"
	if r.sources.Business != nil {
		c, tz, err := r.sources.Business.ReportingPreferences(ctx, businessID)
		if err != nil {
			return domain.DrawerDifferencesReport{}, err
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
		return domain.DrawerDifferencesReport{}, err
	}

	raw, err := r.sources.RegisterSessions.InsightsDrawerCounts(ctx, businessID, startUTC, endUTC, query.LocationID)
	if err != nil {
		return domain.DrawerDifferencesReport{}, err
	}

	// Collect user IDs that may need name resolution via organization/scopes.
	userIDSet := make(map[int64]struct{})
	for _, row := range raw.Rows {
		if row.PosUserAccountID > 0 {
			userIDSet[row.PosUserAccountID] = struct{}{}
		}
		if row.StaffID > 0 {
			userIDSet[row.StaffID] = struct{}{}
		}
	}
	userNames := map[int64]string{}
	if len(userIDSet) > 0 && r.sources.Users != nil {
		ids := make([]int64, 0, len(userIDSet))
		for id := range userIDSet {
			ids = append(ids, id)
		}
		userNames, err = r.sources.Users.InsightsBusinessUserNames(ctx, businessID, ids)
		if err != nil {
			return domain.DrawerDifferencesReport{}, err
		}
	}

	type currencyAcc struct {
		overAmount  currency.Amount
		shortAmount currency.Amount
		netAmount   currency.Amount
		overCount   int64
		shortCount  int64
		exactCount  int64
	}
	type cashierAcc struct {
		key          string
		name         string
		isUnassigned bool
		sessions     map[int64]struct{}
		currencies   map[string]*currencyAcc
	}

	addDiff := func(target map[string]*currencyAcc, code string, diff currency.Amount) {
		acc, ok := target[code]
		if !ok {
			acc = &currencyAcc{}
			target[code] = acc
		}
		switch {
		case diff > 0:
			acc.overAmount += diff
			acc.overCount++
		case diff < 0:
			acc.shortAmount += -diff
			acc.shortCount++
		default:
			acc.exactCount++
		}
		acc.netAmount += diff
	}

	overallCurrencies := make(map[string]*currencyAcc)
	overallSessions := make(map[int64]struct{})
	cashiersByKey := make(map[string]*cashierAcc)

	for _, row := range raw.Rows {
		curr := row.Currency
		if curr == "" {
			curr = baseCurrency
		}
		overallSessions[row.SessionID] = struct{}{}
		addDiff(overallCurrencies, curr, row.Difference)

		key, name, unassigned := resolveCashierIdentity(row, userNames)
		cAcc, ok := cashiersByKey[key]
		if !ok {
			cAcc = &cashierAcc{
				key:          key,
				name:         name,
				isUnassigned: unassigned,
				sessions:     make(map[int64]struct{}),
				currencies:   make(map[string]*currencyAcc),
			}
			cashiersByKey[key] = cAcc
		} else if cAcc.name == "" && name != "" {
			cAcc.name = name
			cAcc.isUnassigned = false
		}
		cAcc.sessions[row.SessionID] = struct{}{}
		addDiff(cAcc.currencies, curr, row.Difference)
	}

	toSortedDiffs := func(m map[string]*currencyAcc) []domain.DrawerCurrencyDifference {
		if len(m) == 0 {
			return []domain.DrawerCurrencyDifference{}
		}
		codes := make([]string, 0, len(m))
		for code := range m {
			codes = append(codes, code)
		}
		sort.Strings(codes)
		out := make([]domain.DrawerCurrencyDifference, 0, len(codes))
		for _, code := range codes {
			acc := m[code]
			minorUnits := 2
			if c, ok := currency.Lookup(code); ok {
				minorUnits = c.MinorUnits
			}
			out = append(out, domain.DrawerCurrencyDifference{
				Currency:    code,
				MinorUnits:  minorUnits,
				OverAmount:  acc.overAmount,
				ShortAmount: acc.shortAmount,
				NetAmount:   acc.netAmount,
				OverCount:   acc.overCount,
				ShortCount:  acc.shortCount,
				ExactCount:  acc.exactCount,
			})
		}
		return out
	}

	allCashiers := make([]domain.CashierDrawerDifference, 0, len(cashiersByKey))
	for _, cAcc := range cashiersByKey {
		allCashiers = append(allCashiers, domain.CashierDrawerDifference{
			CashierKey:   cAcc.key,
			CashierName:  cAcc.name,
			IsUnassigned: cAcc.isUnassigned,
			SessionCount: int64(len(cAcc.sessions)),
			Currencies:   toSortedDiffs(cAcc.currencies),
		})
	}

	discrepancyCount := func(c domain.CashierDrawerDifference) int64 {
		var n int64
		for _, cur := range c.Currencies {
			n += cur.OverCount + cur.ShortCount
		}
		return n
	}

	sort.Slice(allCashiers, func(i, j int) bool {
		di, dj := discrepancyCount(allCashiers[i]), discrepancyCount(allCashiers[j])
		if di != dj {
			return di > dj
		}
		if allCashiers[i].SessionCount != allCashiers[j].SessionCount {
			return allCashiers[i].SessionCount > allCashiers[j].SessionCount
		}
		if allCashiers[i].IsUnassigned != allCashiers[j].IsUnassigned {
			return !allCashiers[i].IsUnassigned
		}
		ni, nj := strings.ToLower(allCashiers[i].CashierName), strings.ToLower(allCashiers[j].CashierName)
		if ni != nj {
			return ni < nj
		}
		return allCashiers[i].CashierKey < allCashiers[j].CashierKey
	})

	totalCashiers := int64(len(allCashiers))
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
	var paged []domain.CashierDrawerDifference
	if start64 >= 0 && start64 < int64(len(allCashiers)) {
		start := int(start64)
		end64 := start64 + int64(limit)
		if end64 > int64(len(allCashiers)) {
			end64 = int64(len(allCashiers))
		}
		paged = allCashiers[start:int(end64)]
	} else {
		paged = []domain.CashierDrawerDifference{}
	}

	return domain.DrawerDifferencesReport{
		From:                           fromDate,
		To:                             toDate,
		Timezone:                       resolvedTZ,
		CountedSessionsCount:           int64(len(overallSessions)),
		OpenSessionsExcluded:           raw.OpenSessionsExcluded,
		UncountedSessionsExcluded:      raw.UncountedSessionsExcluded,
		UncountedCurrencyCountsSkipped: raw.UncountedCurrencyCountsSkipped,
		Totals:                         toSortedDiffs(overallCurrencies),
		Cashiers:                       paged,
		TotalCashiers:                  totalCashiers,
		Page:                           page,
		Limit:                          limit,
	}, nil
}

func resolveCashierIdentity(row poscontract.RegisterDrawerCountRow, userNames map[int64]string) (key, name string, isUnassigned bool) {
	if row.PosUserID > 0 {
		name = row.PosUserName
		if row.PosUserAccountID > 0 {
			if name == "" {
				name = strings.TrimSpace(userNames[row.PosUserAccountID])
			}
			return "user:" + strconv.FormatInt(row.PosUserAccountID, 10), name, name == ""
		}
		return "pos_user:" + strconv.FormatInt(row.PosUserID, 10), name, name == ""
	}
	if row.StaffID > 0 {
		name = strings.TrimSpace(userNames[row.StaffID])
		if name == "" {
			return "unassigned", "", true
		}
		return "user:" + strconv.FormatInt(row.StaffID, 10), name, false
	}
	return "unassigned", "", true
}
