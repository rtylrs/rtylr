package infrastructure

import (
	"database/sql"
	"encoding/json"
	"testing"

	"github.com/voxire/onion/internal/modules/hub_menu/internal/infrastructure/persistence/sqlc"
)

func TestBranchItemPrepMinutesKeepsNullApartFromZero(t *testing.T) {
	if got := branchItemFromRow(sqlc.ListBranchMenuItemsRow{}).PrepMinutes; got != nil {
		t.Fatalf("NULL prep_minutes scanned as %d, want nil", *got)
	}
	zero := branchItemFromRow(sqlc.ListBranchMenuItemsRow{PrepMinutes: sql.NullInt16{Valid: true}}).PrepMinutes
	if zero == nil || *zero != 0 {
		t.Fatalf("stored 0 scanned as %v, want 0", zero)
	}
	if nullPrepMinutes(nil).Valid {
		t.Fatal("unset prep minutes must be written as NULL")
	}
	if v := int32(0); !nullPrepMinutes(&v).Valid {
		t.Fatal("0 prep minutes must be written as a value")
	}
}

func TestMenuProfileFromRow_HidesPlaceholderPublishedJSONWhenUnpublished(t *testing.T) {
	// MySQL returns "{}" from COALESCE(published_config, JSON_OBJECT()) when
	// published_config is NULL on an unpublished draft row.
	unpublished := menuProfileFromRow(sqlc.GetMenuProfileRow{
		ID:              1,
		BusinessID:      42,
		LocationID:      0,
		DraftConfig:     json.RawMessage(`{"mode":"light"}`),
		PublishedConfig: json.RawMessage(`{}`),
		EnabledLocales:  json.RawMessage(`["en","ar"]`),
		IsPublished:     false,
	})
	if unpublished.PublishedConfigJSON != "" {
		t.Fatalf("expected empty PublishedConfigJSON when unpublished, got %q", unpublished.PublishedConfigJSON)
	}
	if unpublished.DraftConfigJSON != `{"mode":"light"}` {
		t.Fatalf("unexpected DraftConfigJSON: %q", unpublished.DraftConfigJSON)
	}

	published := menuProfileFromRow(sqlc.GetMenuProfileRow{
		ID:              1,
		BusinessID:      42,
		LocationID:      0,
		DraftConfig:     json.RawMessage(`{"mode":"light"}`),
		PublishedConfig: json.RawMessage(`{"mode":"dark"}`),
		EnabledLocales:  json.RawMessage(`["en"]`),
		IsPublished:     true,
	})
	if published.PublishedConfigJSON != `{"mode":"dark"}` {
		t.Fatalf("expected published config preserved, got %q", published.PublishedConfigJSON)
	}
}
