package infrastructure

import (
	"context"

	"github.com/voxire/onion/internal/modules/notifications/internal/domain"
	"github.com/voxire/onion/internal/modules/notifications/internal/infrastructure/persistence/sqlc"
)

// FollowAuto records that someone follows a record because they took part in
// it. An earlier explicit choice, follow or unfollow, is kept.
func (r *Repository) FollowAuto(ctx context.Context, s domain.Subject, userID int64, reason string) error {
	return r.queries.FollowAuto(ctx, sqlc.FollowAutoParams{
		BusinessID: s.BusinessID, App: s.App, SubjectType: s.SubjectType, SubjectID: s.SubjectID,
		UserID: userID, Reason: reason,
	})
}

// SetFollowing records an explicit Follow or Unfollow.
func (r *Repository) SetFollowing(ctx context.Context, s domain.Subject, userID int64, following bool) error {
	return r.queries.SetFollowing(ctx, sqlc.SetFollowingParams{
		BusinessID: s.BusinessID, App: s.App, SubjectType: s.SubjectType, SubjectID: s.SubjectID,
		UserID: userID, Following: following,
	})
}

// Follows maps everyone with a follow row on the record to whether they follow it.
func (r *Repository) Follows(ctx context.Context, s domain.Subject) (map[int64]bool, error) {
	rows, err := r.queries.ListFollows(ctx, sqlc.ListFollowsParams{
		BusinessID: s.BusinessID, App: s.App, SubjectType: s.SubjectType, SubjectID: s.SubjectID,
	})
	if err != nil {
		return nil, err
	}
	out := make(map[int64]bool, len(rows))
	for _, row := range rows {
		out[row.UserID] = row.Following
	}
	return out, nil
}

// Following reports the person's own row: whether they follow, and whether
// they ever chose or were added at all.
func (r *Repository) Following(ctx context.Context, s domain.Subject, userID int64) (following, known bool, err error) {
	rows, err := r.queries.GetFollow(ctx, sqlc.GetFollowParams{
		BusinessID: s.BusinessID, App: s.App, SubjectType: s.SubjectType, SubjectID: s.SubjectID, UserID: userID,
	})
	if err != nil || len(rows) == 0 {
		return false, false, err
	}
	return rows[0], true, nil
}

// SetLevel stores a level for a container, or clears it with LevelDefault.
func (r *Repository) SetLevel(ctx context.Context, businessID, userID int64, level domain.ScopeLevel) error {
	if level.Level == domain.LevelDefault {
		return r.queries.DeleteLevel(ctx, sqlc.DeleteLevelParams{
			BusinessID: businessID, UserID: userID, App: level.App, ScopeType: level.ScopeType, ScopeID: level.ScopeID,
		})
	}
	return r.queries.UpsertLevel(ctx, sqlc.UpsertLevelParams{
		BusinessID: businessID, UserID: userID, App: level.App, ScopeType: level.ScopeType, ScopeID: level.ScopeID,
		Level: level.Level,
	})
}

func (r *Repository) CountLevels(ctx context.Context, businessID, userID int64) (int64, error) {
	return r.queries.CountUserLevels(ctx, sqlc.CountUserLevelsParams{BusinessID: businessID, UserID: userID})
}

// ScopeLevels maps everyone with a level on the container to that level.
func (r *Repository) ScopeLevels(ctx context.Context, businessID int64, app, scopeType string, scopeID int64) (map[int64]string, error) {
	rows, err := r.queries.ListScopeLevels(ctx, sqlc.ListScopeLevelsParams{
		BusinessID: businessID, App: app, ScopeType: scopeType, ScopeID: scopeID,
	})
	if err != nil {
		return nil, err
	}
	out := make(map[int64]string, len(rows))
	for _, row := range rows {
		out[row.UserID] = row.Level
	}
	return out, nil
}

// UserLevels lists a person's levels in the business.
func (r *Repository) UserLevels(ctx context.Context, businessID, userID int64) ([]domain.ScopeLevel, error) {
	rows, err := r.queries.ListUserLevels(ctx, sqlc.ListUserLevelsParams{BusinessID: businessID, UserID: userID})
	if err != nil {
		return nil, err
	}
	out := make([]domain.ScopeLevel, 0, len(rows))
	for _, row := range rows {
		out = append(out, domain.ScopeLevel{App: row.App, ScopeType: row.ScopeType, ScopeID: row.ScopeID, Level: row.Level})
	}
	return out, nil
}

func (r *Repository) Keywords(ctx context.Context, businessID, userID int64) ([]string, error) {
	return r.queries.ListKeywords(ctx, sqlc.ListKeywordsParams{BusinessID: businessID, UserID: userID})
}

// ReplaceKeywords swaps the person's keywords for the given list in one go.
func (r *Repository) ReplaceKeywords(ctx context.Context, businessID, userID int64, keywords []string) error {
	return r.inTx(ctx, func(q *sqlc.Queries) error {
		if err := q.DeleteKeywords(ctx, sqlc.DeleteKeywordsParams{BusinessID: businessID, UserID: userID}); err != nil {
			return err
		}
		for _, keyword := range keywords {
			if err := q.InsertKeyword(ctx, sqlc.InsertKeywordParams{BusinessID: businessID, UserID: userID, Keyword: keyword}); err != nil {
				return err
			}
		}
		return nil
	})
}

// BusinessKeywords maps each person in the business to their keywords.
func (r *Repository) BusinessKeywords(ctx context.Context, businessID int64) (map[int64][]string, error) {
	rows, err := r.queries.ListBusinessKeywords(ctx, businessID)
	if err != nil {
		return nil, err
	}
	out := make(map[int64][]string)
	for _, row := range rows {
		out[row.UserID] = append(out[row.UserID], row.Keyword)
	}
	return out, nil
}

func (r *Repository) ImportantPeople(ctx context.Context, businessID, userID int64) ([]int64, error) {
	return r.queries.ListImportantPeople(ctx, sqlc.ListImportantPeopleParams{BusinessID: businessID, UserID: userID})
}

// ReplaceImportantPeople swaps the person's list in one go.
func (r *Repository) ReplaceImportantPeople(ctx context.Context, businessID, userID int64, people []int64) error {
	return r.inTx(ctx, func(q *sqlc.Queries) error {
		if err := q.DeleteImportantPeople(ctx, sqlc.DeleteImportantPeopleParams{BusinessID: businessID, UserID: userID}); err != nil {
			return err
		}
		for _, person := range people {
			if err := q.InsertImportantPerson(ctx, sqlc.InsertImportantPersonParams{BusinessID: businessID, UserID: userID, PersonID: person}); err != nil {
				return err
			}
		}
		return nil
	})
}

func (r *Repository) IsImportantPerson(ctx context.Context, businessID, userID, personID int64) (bool, error) {
	n, err := r.queries.IsImportantPerson(ctx, sqlc.IsImportantPersonParams{BusinessID: businessID, UserID: userID, PersonID: personID})
	return n > 0, err
}
