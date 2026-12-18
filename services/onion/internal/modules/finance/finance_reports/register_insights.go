package financereports

import "context"

func (m *Module) InsightsExpenseCategoryNames(ctx context.Context, businessID int64, ids []int64) (map[int64]string, error) {
	return m.repository.InsightsExpenseCategoryNames(ctx, businessID, ids)
}
