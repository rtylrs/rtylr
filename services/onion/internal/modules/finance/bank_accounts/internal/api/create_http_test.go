package api

import (
	"bytes"
	"context"
	"encoding/json"
	"fmt"
	"net/http"
	"net/http/httptest"
	"testing"

	"github.com/voxire/onion/internal/modules/finance/bank_accounts/internal/application"
	"github.com/voxire/onion/internal/modules/finance/bank_accounts/internal/infrastructure"
	"github.com/voxire/onion/internal/modules/organization/business"
	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/testutil"
	financebankaccountv1 "github.com/voxire/voxie/gen/go/finance/bank_account/v1"
)

func TestCreateBankAccountHTTP_CashZeroNormalBalanceAndTenantIsolation(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()

	const bizA int64 = 987654501
	const userA int64 = 987654502
	const bizB int64 = 987654503
	const userB int64 = 987654504

	testutil.GrantBusinessAccess(t, db, bizA, userA)
	testutil.GrantBusinessAccess(t, db, bizB, userB)
	t.Cleanup(func() {
		_, _ = db.ExecContext(ctx, `DELETE FROM finance_bank_accounts WHERE business_id IN (?, ?)`, bizA, bizB)
	})

	repo := infrastructure.NewRepository(db).WithReportingCurrency(business.NewModule(ctx, db).ReportingCurrency)
	svc := application.NewService(ctx, repo)
	mux := http.NewServeMux()
	if err := financebankaccountv1.RegisterBankAccountServiceServer(NewBankAccountAPI(svc), financebankaccountv1.WithMux(mux)); err != nil {
		t.Fatalf("register: %v", err)
	}

	authCtx := func(bizID, userID int64, isOwner bool, perms ...string) context.Context {
		return authPkg.WithAuthUser(ctx, &authPkg.AuthUser{
			BusinessID: bizID,
			UserID:     userID,
			EffectiveAccess: &authorization.EffectiveAccess{
				BusinessID: bizID,
				IsOwner:    isOwner,
				Apps: []authorization.EffectiveAppAccess{{
					AppID:       authorization.AppFinance,
					Licensed:    true,
					HasAccess:   true,
					Permissions: perms,
				}},
			},
		})
	}

	postAccount := func(reqCtx context.Context, body map[string]any) *httptest.ResponseRecorder {
		raw, err := json.Marshal(body)
		if err != nil {
			t.Fatalf("marshal: %v", err)
		}
		req := httptest.NewRequest(http.MethodPost, "/finance/bank-account/v1/bank-accounts", bytes.NewReader(raw)).WithContext(reqCtx)
		req.Header.Set("Content-Type", "application/json")
		rec := httptest.NewRecorder()
		mux.ServeHTTP(rec, req)
		return rec
	}

	ownerA := authCtx(bizA, userA, true)

	// 1. Cash account with opening balance 0 and empty bank_name / last_four.
	rec := postAccount(ownerA, map[string]any{
		"name":         "Petty Cash",
		"bank_name":    "",
		"account_type": "cash",
		"last_four":    "",
		"balance":      0,
		"currency":     "USD",
		"is_primary":   false,
	})
	if rec.Code != http.StatusOK {
		t.Fatalf("create cash account with balance 0 status = %d (%s), want 200", rec.Code, rec.Body.String())
	}
	var createdCash struct {
		Account struct {
			ID          string  `json:"id"`
			Name        string  `json:"name"`
			AccountType string  `json:"account_type"`
			Balance     float64 `json:"balance"`
		} `json:"account"`
	}
	if err := json.Unmarshal(rec.Body.Bytes(), &createdCash); err != nil {
		t.Fatalf("decode cash response: %v", err)
	}
	if createdCash.Account.ID == "" || createdCash.Account.Name != "Petty Cash" || createdCash.Account.AccountType != "cash" || createdCash.Account.Balance != 0 {
		t.Fatalf("unexpected created cash account: %+v", createdCash.Account)
	}

	// 2. Checking account with normal positive balance.
	rec = postAccount(ownerA, map[string]any{
		"name":         "Operating Checking",
		"bank_name":    "Bank of Beirut",
		"account_type": "checking",
		"last_four":    "4321",
		"balance":      1250.5,
		"currency":     "USD",
		"is_primary":   false,
	})
	if rec.Code != http.StatusOK {
		t.Fatalf("create checking account status = %d (%s), want 200", rec.Code, rec.Body.String())
	}

	// 3. Negative opening balance is rejected (400).
	rec = postAccount(ownerA, map[string]any{
		"name":         "Invalid Negative",
		"bank_name":    "",
		"account_type": "cash",
		"last_four":    "",
		"balance":      -10,
		"currency":     "USD",
		"is_primary":   false,
	})
	if rec.Code != http.StatusBadRequest {
		t.Fatalf("negative balance status = %d (%s), want 400", rec.Code, rec.Body.String())
	}

	// 3b. Role checks: Admin and Finance Manager with finance:bank_feeds:manage succeed;
	// Finance Viewer (view only) and non-Finance member are refused (403).
	adminA := authPkg.WithAuthUser(ctx, &authPkg.AuthUser{
		BusinessID: bizA,
		UserID:     userA,
		EffectiveAccess: &authorization.EffectiveAccess{
			BusinessID: bizA,
			IsAdmin:    true,
			Apps: []authorization.EffectiveAppAccess{{
				AppID:     authorization.AppFinance,
				Licensed:  true,
				HasAccess: true,
			}},
		},
	})
	rec = postAccount(adminA, map[string]any{
		"name":         "Admin Cash",
		"bank_name":    "",
		"account_type": "cash",
		"last_four":    "",
		"balance":      0,
		"currency":     "USD",
		"is_primary":   false,
	})
	if rec.Code != http.StatusOK {
		t.Fatalf("admin create status = %d (%s), want 200", rec.Code, rec.Body.String())
	}

	financeManagerA := authCtx(bizA, userA, false, "finance:bank_feeds:view", "finance:bank_feeds:manage")
	rec = postAccount(financeManagerA, map[string]any{
		"name":         "Manager Cash",
		"bank_name":    "",
		"account_type": "cash",
		"last_four":    "",
		"balance":      50,
		"currency":     "USD",
		"is_primary":   false,
	})
	if rec.Code != http.StatusOK {
		t.Fatalf("finance manager create status = %d (%s), want 200", rec.Code, rec.Body.String())
	}

	financeViewerA := authCtx(bizA, userA, false, "finance:bank_feeds:view")
	rec = postAccount(financeViewerA, map[string]any{
		"name":         "Viewer Blocked",
		"bank_name":    "",
		"account_type": "cash",
		"last_four":    "",
		"balance":      0,
		"currency":     "USD",
		"is_primary":   false,
	})
	if rec.Code != http.StatusForbidden {
		t.Fatalf("finance viewer create status = %d (%s), want 403", rec.Code, rec.Body.String())
	}

	noFinanceUser := authPkg.WithAuthUser(ctx, &authPkg.AuthUser{
		BusinessID: bizA,
		UserID:     userA,
		EffectiveAccess: &authorization.EffectiveAccess{
			BusinessID: bizA,
			Apps: []authorization.EffectiveAppAccess{{
				AppID:     authorization.AppHR,
				Licensed:  true,
				HasAccess: true,
			}},
		},
	})
	rec = postAccount(noFinanceUser, map[string]any{
		"name":         "No Finance Blocked",
		"bank_name":    "",
		"account_type": "cash",
		"last_four":    "",
		"balance":      0,
		"currency":     "USD",
		"is_primary":   false,
	})
	if rec.Code != http.StatusForbidden {
		t.Fatalf("non-finance member create status = %d (%s), want 403", rec.Code, rec.Body.String())
	}

	// 4. List for bizA returns all 4 created accounts (including balance 0).
	listReq := httptest.NewRequest(http.MethodGet, "/finance/bank-account/v1/bank-accounts?page=1&limit=100", nil).WithContext(ownerA)
	listRec := httptest.NewRecorder()
	mux.ServeHTTP(listRec, listReq)
	if listRec.Code != http.StatusOK {
		t.Fatalf("list bizA status = %d (%s), want 200", listRec.Code, listRec.Body.String())
	}
	var listA struct {
		Accounts []struct {
			ID string `json:"id"`
		} `json:"accounts"`
	}
	if err := json.Unmarshal(listRec.Body.Bytes(), &listA); err != nil {
		t.Fatalf("decode listA: %v", err)
	}
	if len(listA.Accounts) != 4 {
		t.Fatalf("bizA account count = %d, want 4", len(listA.Accounts))
	}

	// 5. Two-business isolation: bizB cannot list or get bizA's account.
	ownerB := authCtx(bizB, userB, true)
	listReqB := httptest.NewRequest(http.MethodGet, "/finance/bank-account/v1/bank-accounts?page=1&limit=100", nil).WithContext(ownerB)
	listRecB := httptest.NewRecorder()
	mux.ServeHTTP(listRecB, listReqB)
	var listB struct {
		Accounts []struct {
			ID string `json:"id"`
		} `json:"accounts"`
	}
	if err := json.Unmarshal(listRecB.Body.Bytes(), &listB); err != nil {
		t.Fatalf("decode listB: %v", err)
	}
	if len(listB.Accounts) != 0 {
		t.Fatalf("bizB saw %d accounts from bizA, want 0", len(listB.Accounts))
	}

	getReqB := httptest.NewRequest(http.MethodGet, fmt.Sprintf("/finance/bank-account/v1/bank-accounts/%s", createdCash.Account.ID), nil).WithContext(ownerB)
	getRecB := httptest.NewRecorder()
	mux.ServeHTTP(getRecB, getReqB)
	if getRecB.Code != http.StatusNotFound {
		t.Fatalf("bizB get bizA account status = %d (%s), want 404", getRecB.Code, getRecB.Body.String())
	}
}
