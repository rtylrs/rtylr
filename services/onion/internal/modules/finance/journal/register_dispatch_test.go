package journal

import (
	"context"
	"encoding/json"
	"errors"
	"testing"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/modules/finance/journal/internal/application"
	"github.com/voxire/onion/internal/platform/eventbus"
)

func registerFact(t *testing.T) eventbus.Event {
	t.Helper()
	payload, err := json.Marshal(poscontract.RecordedRegisterEntry{
		LocationID: 4, Type: "drop", From: "drawer", To: "safe", Amount: "5.000", Currency: "USD", OccurredOn: "2026-12-15",
	})
	if err != nil {
		t.Fatal(err)
	}
	return eventbus.Event{ID: 1, BusinessID: 101, Type: poscontract.RegisterEntryRecordedType, SubjectType: poscontract.RegisterEntrySubjectType, SubjectID: 501, Payload: payload}
}

func TestDispatchEventIgnoresOtherFacts(t *testing.T) {
	m := &Module{service: application.NewService(context.Background(), nil)}
	if err := m.DispatchEvent(context.Background(), eventbus.Event{Type: poscontract.OrderChargedToAccountType}); err != nil {
		t.Fatalf("another fact was not ignored: %v", err)
	}
}

func TestDispatchEventRefusesARegisterFactWithoutItsSubject(t *testing.T) {
	m := &Module{service: application.NewService(context.Background(), nil)}
	fact := registerFact(t)
	fact.SubjectID = 0
	if err := m.DispatchEvent(context.Background(), fact); err == nil {
		t.Fatal("a fact without its entry was accepted")
	}
}

func TestDispatchEventKeepsTheFactUntilTheAccountsAreWired(t *testing.T) {
	m := &Module{service: application.NewService(context.Background(), nil)}
	err := m.DispatchEvent(context.Background(), registerFact(t))
	if !errors.Is(err, application.ErrRegisterPostingNotWired) {
		t.Fatalf("got %v, want the fact kept for another delivery", err)
	}
}
