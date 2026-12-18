package api

import (
	"errors"
	"fmt"
	"net/http"
	"testing"

	"github.com/voxire/onion/internal/modules/pos/orders/internal/application"
	"github.com/voxire/onion/internal/modules/pos/orders/internal/domain"
	"github.com/voxire/onion/internal/platform/onekiterrors"
)

func TestARefusedPINSignInIsAnsweredAsItIs(t *testing.T) {
	expired := onekiterrors.New(http.StatusUnauthorized, "PIN sign-in has expired: enter your PIN again")
	refused := fmt.Errorf("void: %w", &application.ActorRefusedError{Err: expired})

	for name, got := range map[string]error{
		"void":   voidOrderError(refused),
		"resume": mapOrderCompatError(refused),
		"helper": orderRefusal(refused),
	} {
		if got != expired {
			t.Fatalf("%s answered %v, want the PIN refusal itself", name, got)
		}
	}
	if orderRefusal(errors.New("db down")) != nil {
		t.Fatal("an ordinary failure was taken for a PIN refusal")
	}
}

func TestAReasonRefusalIsABadRequest(t *testing.T) {
	refused := fmt.Errorf("refund: %w", &domain.ReasonError{Message: "A note is required when the reason is Other"})
	for name, got := range map[string]error{
		"void":   voidOrderError(refused),
		"resume": mapOrderCompatError(refused),
		"helper": orderRefusal(refused),
	} {
		var httpErr *onekiterrors.Error
		if !errors.As(got, &httpErr) || int(httpErr.GetStatusCode()) != http.StatusBadRequest || httpErr.Error() == "" {
			t.Fatalf("%s answered %v, want 400 with the reason's message", name, got)
		}
	}
}
