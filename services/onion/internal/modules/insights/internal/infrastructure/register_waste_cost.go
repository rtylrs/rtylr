package infrastructure

import (
	"context"
	"math/big"
	"sort"
	"strconv"
	"strings"

	erpcontract "github.com/voxire/onion/internal/contracts/erp"
	"github.com/voxire/onion/internal/modules/insights/internal/domain"
	"github.com/voxire/onion/internal/platform/currency"
)

var (
	billionthsPerThousandth = big.NewInt(1_000_000)
	halfBillionthStep       = big.NewInt(500_000)
)

// multiplyQtyAndUnitCost computes exact wasted cost in currency.Amount
// (thousandths) from quantity in thousandths (10^-3) and unit cost in
// millionths (10^-6), rounding half-up without floating point.
func multiplyQtyAndUnitCost(qtyThousandths, unitCostMicros int64) currency.Amount {
	if qtyThousandths <= 0 || unitCostMicros <= 0 {
		return 0
	}
	prod := new(big.Int).Mul(big.NewInt(qtyThousandths), big.NewInt(unitCostMicros))
	prod.Add(prod, halfBillionthStep)
	prod.Quo(prod, billionthsPerThousandth)
	return currency.Amount(prod.Int64())
}

func (r *Repository) GetRegisterWasteCostReport(
	ctx context.Context,
	businessID int64,
	query domain.WasteCostQuery,
) (domain.WasteCostReport, error) {
	if r.sources.RegisterWasteERP == nil {
		return domain.WasteCostReport{}, domain.ErrRegisterSourceMissing
	}
	if query.LocationID != nil && *query.LocationID > 0 {
		if r.sources.RegisterLocations == nil {
			return domain.WasteCostReport{}, domain.ErrRegisterSourceMissing
		}
		exists, err := r.sources.RegisterLocations.InsightsLocationExists(ctx, businessID, *query.LocationID)
		if err != nil {
			return domain.WasteCostReport{}, err
		}
		if !exists {
			return domain.WasteCostReport{}, domain.ErrRegisterLocationNotFound
		}
	}

	baseCurrency, timezone := "USD", "UTC"
	if r.sources.Business != nil {
		c, tz, err := r.sources.Business.ReportingPreferences(ctx, businessID)
		if err != nil {
			return domain.WasteCostReport{}, err
		}
		if normalized := currency.Normalize(c); normalized != "" {
			baseCurrency = normalized
		}
		if strings.TrimSpace(tz) != "" {
			timezone = tz
		}
	}

	fromDate, toDate, fromUTC, toUTC, resolvedTZ, err := domain.ResolveReportDateRange(query.From, query.To, timezone, nowFn())
	if err != nil {
		return domain.WasteCostReport{}, err
	}

	var posLocInputs []erpcontract.RegisterPOSLocationInput
	var legacyInputs []erpcontract.RegisterLegacyWasteInput
	if r.sources.RegisterWastePOS != nil {
		posMeta, err := r.sources.RegisterWastePOS.InsightsPOSLocationsMeta(ctx, businessID)
		if err != nil {
			return domain.WasteCostReport{}, err
		}
		posLocInputs = make([]erpcontract.RegisterPOSLocationInput, 0, len(posMeta))
		for _, m := range posMeta {
			posLocInputs = append(posLocInputs, erpcontract.RegisterPOSLocationInput{
				ID:          m.ID,
				Name:        m.Name,
				WarehouseID: m.WarehouseID,
			})
		}
		legacyRows, err := r.sources.RegisterWastePOS.InsightsLegacyWasteMovements(ctx, businessID, fromUTC, toUTC, query.LocationID)
		if err != nil {
			return domain.WasteCostReport{}, err
		}
		legacyInputs = make([]erpcontract.RegisterLegacyWasteInput, 0, len(legacyRows))
		for _, row := range legacyRows {
			legacyInputs = append(legacyInputs, erpcontract.RegisterLegacyWasteInput{
				ID:                  row.ID,
				BranchID:            row.BranchID,
				BranchName:          row.BranchName,
				ProductID:           row.ProductID,
				QuantityThousandths: row.QuantityThousandths,
				CreatedAt:           row.CreatedAt,
			})
		}
	}

	rows, err := r.sources.RegisterWasteERP.InsightsWasteEntries(
		ctx,
		businessID,
		fromUTC,
		toUTC,
		posLocInputs,
		query.LocationID,
		legacyInputs,
		baseCurrency,
	)
	if err != nil {
		return domain.WasteCostReport{}, err
	}

	type groupAcc struct {
		key            string
		label          string
		isUnassigned   bool
		unit           string
		entryCount     int64
		qtyThousandths int64
		hasQty         bool
		totals         map[string]currency.Amount
		missingCount   int64
		estimatedCount int64
	}

	overallTotals := make(map[string]currency.Amount)
	var overallEntries, costLayerEntries, fallbackProductEntries, missingCostEntries int64
	groupsByKey := make(map[string]*groupAcc)

	for _, row := range rows {
		if row.QuantityThousandths <= 0 {
			continue
		}
		overallEntries++

		var key, label, unit string
		var isUnassigned, hasQty bool
		if query.GroupBy == domain.RegisterWasteGroupByLocation {
			if row.LocationKey == "" || row.LocationName == "" {
				key = "unassigned"
				isUnassigned = true
			} else {
				key = row.LocationKey
				label = row.LocationName
			}
		} else {
			hasQty = true
			if row.ProductID <= 0 || row.ProductName == "" {
				key = "unassigned"
				isUnassigned = true
			} else {
				key = strconv.FormatInt(row.ProductID, 10)
				label = row.ProductName
				unit = row.ProductUnit
			}
		}

		acc, ok := groupsByKey[key]
		if !ok {
			acc = &groupAcc{
				key:          key,
				label:        label,
				isUnassigned: isUnassigned,
				unit:         unit,
				hasQty:       hasQty,
				totals:       make(map[string]currency.Amount),
			}
			groupsByKey[key] = acc
		}
		acc.entryCount++
		if hasQty {
			acc.qtyThousandths += row.QuantityThousandths
		}

		switch row.CostBasis {
		case erpcontract.WasteCostBasisCostLayer:
			costLayerEntries++
			acc.estimatedCount++
			cost := multiplyQtyAndUnitCost(row.QuantityThousandths, row.UnitCostMicros)
			curr := currency.Normalize(row.Currency)
			if curr == "" {
				curr = baseCurrency
			}
			acc.totals[curr] += cost
			overallTotals[curr] += cost
		case erpcontract.WasteCostBasisProductCost:
			fallbackProductEntries++
			acc.estimatedCount++
			cost := multiplyQtyAndUnitCost(row.QuantityThousandths, row.UnitCostMicros)
			curr := currency.Normalize(row.Currency)
			if curr == "" {
				curr = baseCurrency
			}
			acc.totals[curr] += cost
			overallTotals[curr] += cost
		default:
			missingCostEntries++
			acc.missingCount++
		}
	}

	allGroups := make([]domain.WasteCostGroup, 0, len(groupsByKey))
	for _, acc := range groupsByKey {
		allGroups = append(allGroups, domain.WasteCostGroup{
			Key:                   acc.key,
			Label:                 acc.label,
			IsUnassigned:          acc.isUnassigned,
			Unit:                  acc.unit,
			EntryCount:            acc.entryCount,
			QuantityThousandths:   acc.qtyThousandths,
			HasQuantity:           acc.hasQty,
			Totals:                sortedCurrencyTotals(acc.totals),
			MissingCostEntryCount: acc.missingCount,
			EstimatedEntryCount:   acc.estimatedCount,
		})
	}

	sort.Slice(allGroups, func(i, j int) bool {
		ci, hasI := baseAmountForCurrency(allGroups[i].Totals, baseCurrency)
		cj, hasJ := baseAmountForCurrency(allGroups[j].Totals, baseCurrency)
		if hasI != hasJ {
			return hasI
		}
		if hasI && ci != cj {
			return ci > cj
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
	var paged []domain.WasteCostGroup
	if start64 >= 0 && start64 < int64(len(allGroups)) {
		start := int(start64)
		end64 := start64 + int64(limit)
		if end64 > int64(len(allGroups)) {
			end64 = int64(len(allGroups))
		}
		paged = allGroups[start:int(end64)]
	} else {
		paged = []domain.WasteCostGroup{}
	}

	return domain.WasteCostReport{
		From:                     fromDate,
		To:                       toDate,
		Timezone:                 resolvedTZ,
		GroupBy:                  query.GroupBy,
		EntryCount:               overallEntries,
		Totals:                   sortedCurrencyTotals(overallTotals),
		IsEstimated:              costLayerEntries > 0 || fallbackProductEntries > 0,
		CostLayerEntryCount:      costLayerEntries,
		FallbackProductCostCount: fallbackProductEntries,
		MissingCostEntryCount:    missingCostEntries,
		Groups:                   paged,
		TotalGroups:              totalGroups,
		Page:                     page,
		Limit:                    limit,
	}, nil
}
