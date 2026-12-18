package http

import (
	"context"
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"testing"

	authPkg "github.com/voxire/onion/internal/platform/auth"
)

type businessMismatchValidator struct {
	businessID int64
	userID     int64
}

func (v businessMismatchValidator) ResolveTokenValidator(context.Context, authPkg.ProductPlatform) authPkg.TokenValidator {
	return v
}

func (v businessMismatchValidator) ValidateToken(context.Context, string) (int64, error) {
	return v.userID, nil
}

func (v businessMismatchValidator) ValidateTokenFull(context.Context, string) (*authPkg.TokenClaims, error) {
	return &authPkg.TokenClaims{
		UserID:     v.userID,
		BusinessID: v.businessID,
	}, nil
}

func TestAuthMiddlewareBusinessHeaderGuard(t *testing.T) {
	policy := NewRouteAccessPolicy()
	policy.RegisterAnonymousRoutes("/public/ping")

	const (
		businessA int64 = 101
		businessB int64 = 202
	)

	mw := GetAuthMiddlewareFunc(policy, businessMismatchValidator{businessID: businessA, userID: 7})

	t.Run("rejects request when X-Business-Id differs from token business", func(t *testing.T) {
		called := false
		handler := mw(http.HandlerFunc(func(w http.ResponseWriter, _ *http.Request) {
			called = true
			w.WriteHeader(http.StatusOK)
		}))

		req := httptest.NewRequest(http.MethodPost, "/pos/orders/v1/orders", nil)
		req.Header.Set(AuthHeaderKey, "Bearer token-biz-a")
		req.Header.Set(BusinessIDHeaderKey, "202")
		rec := httptest.NewRecorder()

		handler.ServeHTTP(rec, req)

		if called {
			t.Fatal("downstream handler should not run on business mismatch")
		}
		if rec.Code != http.StatusConflict {
			t.Fatalf("status = %d, want %d", rec.Code, http.StatusConflict)
		}
		var body map[string]string
		if err := json.Unmarshal(rec.Body.Bytes(), &body); err != nil {
			t.Fatalf("decode response body: %v", err)
		}
		if body["code"] != BusinessMismatchCode {
			t.Fatalf("code = %q, want %q", body["code"], BusinessMismatchCode)
		}
		if body["message"] == "" {
			t.Fatal("expected non-empty mismatch message")
		}
	})

	t.Run("rejects malformed or non-positive X-Business-Id", func(t *testing.T) {
		for _, headerVal := range []string{"abc", "0", "-5"} {
			called := false
			handler := mw(http.HandlerFunc(func(w http.ResponseWriter, _ *http.Request) {
				called = true
				w.WriteHeader(http.StatusOK)
			}))
			req := httptest.NewRequest(http.MethodGet, "/pos/orders/v1/orders", nil)
			req.Header.Set(AuthHeaderKey, "Bearer token-biz-a")
			req.Header.Set(BusinessIDHeaderKey, headerVal)
			rec := httptest.NewRecorder()

			handler.ServeHTTP(rec, req)

			if called {
				t.Fatalf("header %q: downstream handler should not run", headerVal)
			}
			if rec.Code != http.StatusConflict {
				t.Fatalf("header %q: status = %d, want %d", headerVal, rec.Code, http.StatusConflict)
			}
		}
	})

	t.Run("allows request when X-Business-Id matches token business", func(t *testing.T) {
		called := false
		handler := mw(http.HandlerFunc(func(w http.ResponseWriter, _ *http.Request) {
			called = true
			w.WriteHeader(http.StatusOK)
		}))

		req := httptest.NewRequest(http.MethodPost, "/pos/orders/v1/orders", nil)
		req.Header.Set(AuthHeaderKey, "Bearer token-biz-a")
		req.Header.Set(BusinessIDHeaderKey, "101")
		rec := httptest.NewRecorder()

		handler.ServeHTTP(rec, req)

		if !called || rec.Code != http.StatusOK {
			t.Fatalf("called=%v status=%d, want called=true status=200", called, rec.Code)
		}
	})

	t.Run("allows authenticated request when X-Business-Id is absent for older builds and MCP", func(t *testing.T) {
		called := false
		handler := mw(http.HandlerFunc(func(w http.ResponseWriter, _ *http.Request) {
			called = true
			w.WriteHeader(http.StatusOK)
		}))

		req := httptest.NewRequest(http.MethodGet, "/crm/customers", nil)
		req.Header.Set(AuthHeaderKey, "Bearer token-biz-a")
		rec := httptest.NewRecorder()

		handler.ServeHTTP(rec, req)

		if !called || rec.Code != http.StatusOK {
			t.Fatalf("called=%v status=%d, want called=true status=200", called, rec.Code)
		}
	})

	t.Run("does not enforce header on public anonymous routes", func(t *testing.T) {
		called := false
		handler := mw(http.HandlerFunc(func(w http.ResponseWriter, _ *http.Request) {
			called = true
			w.WriteHeader(http.StatusOK)
		}))

		req := httptest.NewRequest(http.MethodGet, "/public/ping", nil)
		req.Header.Set(BusinessIDHeaderKey, "202")
		rec := httptest.NewRecorder()

		handler.ServeHTTP(rec, req)

		if !called || rec.Code != http.StatusOK {
			t.Fatalf("public route: called=%v status=%d, want called=true status=200", called, rec.Code)
		}
	})

	_ = businessB
}
