package insightsadapters

import (
	"context"
	"strings"

	"github.com/voxire/onion/internal/modules/organization/scopes"
)

// BusinessUserNamesAdapter resolves business-scoped display names for user IDs
// through organization/scopes without granting access or reading foreign tables.
type BusinessUserNamesAdapter struct {
	reader *scopes.Reader
}

func NewBusinessUserNamesAdapter(reader *scopes.Reader) *BusinessUserNamesAdapter {
	return &BusinessUserNamesAdapter{reader: reader}
}

func (a *BusinessUserNamesAdapter) InsightsBusinessUserNames(ctx context.Context, businessID int64, userIDs []int64) (map[int64]string, error) {
	out := make(map[int64]string)
	if a == nil || a.reader == nil || len(userIDs) == 0 {
		return out, nil
	}
	users, err := a.reader.BusinessUsers(ctx, businessID, userIDs)
	if err != nil {
		return nil, err
	}
	for _, u := range users {
		name := strings.TrimSpace(u.Name)
		if name == "" {
			name = strings.TrimSpace(u.Email)
		}
		if name != "" {
			out[u.ID] = name
		}
	}
	return out, nil
}
