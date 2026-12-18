package application

import (
	"context"
	"errors"
	"testing"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/modules/finance/expenses/internal/domain"
	"github.com/voxire/onion/internal/platform/cache/cacher"
	"github.com/voxire/onion/internal/platform/currency"
)

type dollars struct{}

func (dollars) Quote(context.Context, int64, string) (currency.Quote, error) {
	return currency.Quote{Base: currency.Currency{Code: "USD", MinorUnits: 2}}, nil
}

// The version a manager was refused for may be the one in the cache, kept there
// by a read during someone else's review. Looking again has to show the new one.
func TestAStaleReviewDropsTheCachedExpense(t *testing.T) {
	ctx := context.Background()
	if err := cacher.InitializeLocalCache(ctx); err != nil {
		t.Fatal(err)
	}
	cacher.DisableRedisForProcess(ctx)
	const business, id = int64(992001), int64(7)
	entry := int64(5)
	expense := domain.Expense{ID: id, BusinessID: business, SourceType: domain.SourceRegisterEntry, SourceID: &entry}
	repo := &mockRepo{listResult: []domain.Expense{expense}, updErr: domain.ErrReviewStale}
	s := &Service{repo: repo}
	s.SetRegisterReviews(RegisterReviews{Entries: struct {
		poscontract.RegisterExpenseReviews
	}{}, Quotes: dollars{}})

	if _, err := s.GetByID(ctx, business, id); err != nil {
		t.Fatal(err)
	}
	repo.listResult[0].ReviewVersion = 1
	if seen, _ := s.GetByID(ctx, business, id); seen.ReviewVersion != 0 {
		t.Fatalf("version %d was not cached, so this test shows nothing", seen.ReviewVersion)
	}
	if _, err := s.ReviewRegisterExpense(ctx, domain.ReviewInput{BusinessID: business, ExpenseID: id, ReviewerID: 1, Action: domain.ReviewActionConfirm}); !errors.Is(err, domain.ErrReviewStale) {
		t.Fatalf("review: %v", err)
	}
	if seen, err := s.GetByID(ctx, business, id); err != nil || seen.ReviewVersion != 1 {
		t.Fatalf("version %d after the refusal (%v), want 1", seen.ReviewVersion, err)
	}
}
