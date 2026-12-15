package api

import (
	"errors"
	"fmt"
	"net/http"
	"testing"

	"github.com/voxire/onion/internal/modules/pos/orders/internal/application"
	"github.com/voxire/onion/internal/platform/onekiterrors"
)

func TestARefusedPINSignInIsAnsweredAsItIs(t *testing.T) {
	expired := onekiterrors.New(http.StatusUnauthorized, "PIN sign-in has expired: enter your PIN again")
	refused := fmt.Errorf("void: %w", &application.ActorRefusedError{Err: expired})

	for name, got := range map[string]error{
		"void":   voidOrderError(refused),
		"resume": mapOrderCompatError(refused),
		"helper": actorRefusal(refused),
	} {
		if got != expired {
			t.Fatalf("%s answered %v, want the PIN refusal itself", name, got)
		}
	}
	if actorRefusal(errors.New("db down")) != nil {
		t.Fatal("an ordinary failure was taken for a PIN refusal")
	}
}
