package orders

import (
	"bytes"
	"context"
	"encoding/json"
	"fmt"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/pos/orders/internal/api"
	"github.com/voxire/onion/internal/modules/pos/orders/internal/domain"
	"github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	serverHttp "github.com/voxire/onion/internal/platform/server/http"
	"github.com/voxire/onion/internal/testutil"
)

func TestCreateOrder_ReturnsStructuredFailingItemIDsAcrossTwoBusinesses(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.WithoutCancel(context.Background())

	const (
		businessA int64 = testutil.OwnerID
		businessB int64 = 991402
		missingID int64 = 999888777
	)
	suffix := time.Now().UnixNano()

	insertProduct := func(businessID int64, name string, price float64) int64 {
		t.Helper()
		res, err := db.ExecContext(ctx,
			`INSERT INTO erp_products (owner_id, business_id, name, sku, sale_price, tax_rate, is_active) VALUES (?, ?, ?, ?, ?, 0, 1)`,
			businessID, businessID, name, fmt.Sprintf("SKU-%d-%d", businessID, suffix), price)
		if err != nil {
			t.Fatalf("insert product %s: %v", name, err)
		}
		id, err := res.LastInsertId()
		if err != nil {
			t.Fatalf("product id: %v", err)
		}
		t.Cleanup(func() { _, _ = db.ExecContext(ctx, `DELETE FROM erp_products WHERE id = ?`, id) })
		return id
	}

	productA := insertProduct(businessA, "Valid-Item-A", 6.50)
	productB := insertProduct(businessB, "BusinessB-Secret-Blend", 9.00)

	mod := NewModule(ctx, db).WithSalesProductReader(func(readCtx context.Context, businessID, productID int64) (string, string, string, string, error) {
		var name, sku, price, tax string
		err := db.QueryRowContext(readCtx,
			`SELECT name, COALESCE(sku, ''), COALESCE(CAST(sale_price AS CHAR), '0'), COALESCE(CAST(tax_rate AS CHAR), '0')
			 FROM erp_products WHERE business_id = ? AND id = ?`,
			businessID, productID,
		).Scan(&name, &sku, &price, &tax)
		return name, sku, price, tax, err
	})

	mux := http.NewServeMux()
	mod.RegisterAPI(mux)

	payload := map[string]any{
		"location_id":    "3001",
		"type":           "takeaway",
		"payment_method": "cash",
		"items": []map[string]any{
			{"menu_item_id": fmt.Sprintf("%d", productA), "name": "Valid-Item-A", "quantity": 1, "unit_price": 6.50},
			{"menu_item_id": fmt.Sprintf("%d", missingID), "name": "Deleted Item", "quantity": 1, "unit_price": 4.00},
			{"menu_item_id": fmt.Sprintf("%d", productB), "name": "Stale Foreign Item", "quantity": 1, "unit_price": 9.00},
		},
	}
	raw, err := json.Marshal(payload)
	if err != nil {
		t.Fatalf("marshal payload: %v", err)
	}

	req := httptest.NewRequest(http.MethodPost, "/pos/orders/v1/orders", bytes.NewReader(raw))
	req.Header.Set("Content-Type", "application/json")
	reqCtx := auth.WithAuthUser(req.Context(), &auth.AuthUser{
		UserID:     businessA,
		BusinessID: businessA,
		EffectiveAccess: &authorization.EffectiveAccess{
			BusinessID: businessA,
			IsOwner:    true,
			Apps: []authorization.EffectiveAppAccess{
				{
					AppID:       authorization.AppPOS,
					Licensed:    true,
					HasAccess:   true,
					Permissions: []string{"pos:orders:create"},
					PermissionScopes: map[string][]authorization.Scope{
						"pos:orders:create": {{Type: "pos_location", ID: "3001"}},
					},
				},
			},
		},
	})
	req = req.WithContext(reqCtx)

	rec := httptest.NewRecorder()
	mux.ServeHTTP(rec, req)

	if rec.Code != http.StatusBadRequest {
		t.Fatalf("POST /pos/orders/v1/orders status = %d, want 400 (body: %s)", rec.Code, rec.Body.String())
	}
	if strings.Contains(rec.Body.String(), "BusinessB-Secret-Blend") {
		t.Fatalf("error body leaked Business B product name: %s", rec.Body.String())
	}

	var resp struct {
		Message            string  `json:"message"`
		Code               string  `json:"code"`
		FailingMenuItemIDs []int64 `json:"failing_menu_item_ids"`
		FailingComboIDs    []int64 `json:"failing_combo_ids"`
		FailingModifierIDs []int64 `json:"failing_modifier_ids"`
	}
	if decErr := json.Unmarshal(rec.Body.Bytes(), &resp); decErr != nil {
		t.Fatalf("decode response: %v (body: %s)", decErr, rec.Body.String())
	}
	if resp.Message != "Item price could not be resolved" {
		t.Fatalf("message = %q, want %q", resp.Message, "Item price could not be resolved")
	}
	if resp.Code != "unresolved_item_price" {
		t.Fatalf("code = %q, want unresolved_item_price", resp.Code)
	}
	if len(resp.FailingMenuItemIDs) != 2 || resp.FailingMenuItemIDs[0] != missingID || resp.FailingMenuItemIDs[1] != productB {
		t.Fatalf("failing_menu_item_ids = %v, want [%d %d]", resp.FailingMenuItemIDs, missingID, productB)
	}
	if len(resp.FailingComboIDs) != 0 || len(resp.FailingModifierIDs) != 0 {
		t.Fatalf("unexpected combo/modifier failing IDs: combos=%v modifiers=%v", resp.FailingComboIDs, resp.FailingModifierIDs)
	}
}

func TestCreateOrderCompat_ReturnsStructuredFailingComboAndModifierIDs(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.WithoutCancel(context.Background())

	const (
		businessA int64 = testutil.OwnerID
		businessB int64 = 991403
	)
	suffix := time.Now().UnixNano()

	prodARes, err := db.ExecContext(ctx,
		`INSERT INTO erp_products (owner_id, business_id, name, sku, sale_price, tax_rate, is_active) VALUES (?, ?, 'Latte', ?, 5.00, 0, 1)`,
		businessA, businessA, fmt.Sprintf("SKU-COMPAT-%d", suffix))
	if err != nil {
		t.Fatalf("insert product A: %v", err)
	}
	productA, _ := prodARes.LastInsertId()
	t.Cleanup(func() { _, _ = db.ExecContext(ctx, `DELETE FROM erp_products WHERE id = ?`, productA) })

	comboBRes, err := db.ExecContext(ctx,
		`INSERT INTO pos_combos (owner_id, business_id, name, price, is_active) VALUES (?, ?, 'BusinessB-Combo', 12.00, 1)`,
		businessB, businessB)
	if err != nil {
		t.Fatalf("insert combo B: %v", err)
	}
	comboB, _ := comboBRes.LastInsertId()
	t.Cleanup(func() { _, _ = db.ExecContext(ctx, `DELETE FROM pos_combos WHERE id = ?`, comboB) })

	modBRes, err := db.ExecContext(ctx,
		`INSERT INTO pos_modifiers (owner_id, business_id, name, price_delta, group_name) VALUES (?, ?, 'BusinessB-Syrup', 1.50, 'Syrups')`,
		businessB, businessB)
	if err != nil {
		t.Fatalf("insert modifier B: %v", err)
	}
	modB, _ := modBRes.LastInsertId()
	t.Cleanup(func() { _, _ = db.ExecContext(ctx, `DELETE FROM pos_modifiers WHERE id = ?`, modB) })

	mod := NewModule(ctx, db).WithSalesProductReader(func(readCtx context.Context, businessID, productID int64) (string, string, string, string, error) {
		var name, sku, price, tax string
		err := db.QueryRowContext(readCtx,
			`SELECT name, COALESCE(sku, ''), COALESCE(CAST(sale_price AS CHAR), '0'), COALESCE(CAST(tax_rate AS CHAR), '0')
			 FROM erp_products WHERE business_id = ? AND id = ?`,
			businessID, productID,
		).Scan(&name, &sku, &price, &tax)
		return name, sku, price, tax, err
	})

	staffRes, err := db.ExecContext(ctx,
		`INSERT INTO users (full_name, email, password_hash, business_id) VALUES (?, ?, 'hash', ?)`,
		"Compat Staff A", fmt.Sprintf("compat-staff-a-%d@example.test", suffix), businessA)
	if err != nil {
		t.Fatalf("insert staff A: %v", err)
	}
	staffA, _ := staffRes.LastInsertId()
	t.Cleanup(func() { _, _ = db.ExecContext(ctx, `DELETE FROM users WHERE id = ?`, staffA) })
	if _, err := db.ExecContext(ctx,
		`INSERT INTO authorization_business_members (business_id, user_id, member_type, status) VALUES (?, ?, 'member', 'active')`,
		businessA, staffA); err != nil {
		t.Fatalf("insert membership staff A: %v", err)
	}
	t.Cleanup(func() {
		_, _ = db.ExecContext(ctx, `DELETE FROM authorization_business_members WHERE business_id = ? AND user_id = ?`, businessA, staffA)
	})

	sessionA, err := mod.service.OpenSession(ctx, businessA, staffA, domain.OpenSessionInput{LocationID: 3001, OpeningCash: 50})
	if err != nil {
		t.Fatalf("open session A: %v", err)
	}
	t.Cleanup(func() { _, _ = db.ExecContext(ctx, `DELETE FROM pos_sessions WHERE id = ?`, sessionA) })

	reqCtx := auth.WithAuthUser(ctx, &auth.AuthUser{
		UserID:     staffA,
		BusinessID: businessA,
		EffectiveAccess: &authorization.EffectiveAccess{
			BusinessID: businessA,
			IsOwner:    true,
			Apps: []authorization.EffectiveAppAccess{
				{
					AppID:       authorization.AppPOS,
					Licensed:    true,
					HasAccess:   true,
					Permissions: []string{"pos:orders:create"},
					PermissionScopes: map[string][]authorization.Scope{
						"pos:orders:create": {{Type: "pos_location", ID: "3001"}},
					},
				},
			},
		},
	})

	handler := &api.CreateOrderCompatHandler{Service: mod.service}
	_, serveErr := handler.Serve(reqCtx, &api.CreateOrderCompatRequest{
		SessionID:     sessionA,
		LocationID:    3001,
		Type:          "takeaway",
		PaymentMethod: "cash",
		Items: []api.OrderCompatItemInput{
			{MenuItemID: productA, ModifierIDs: []int64{modB}, Name: "Latte", Quantity: 1, UnitPrice: 6.50},
			{ComboID: comboB, Name: "Stale Combo", Quantity: 1, UnitPrice: 12.00},
		},
	})
	if serveErr == nil {
		t.Fatal("expected error for foreign combo and modifier, got nil")
	}

	rec := httptest.NewRecorder()
	serverHttp.WriteOneKitError(reqCtx, rec, serveErr)
	if rec.Code != http.StatusBadRequest {
		t.Fatalf("compat status = %d, want 400 (body: %s)", rec.Code, rec.Body.String())
	}
	if strings.Contains(rec.Body.String(), "BusinessB-") {
		t.Fatalf("compat error leaked Business B names: %s", rec.Body.String())
	}

	var resp struct {
		Message            string  `json:"message"`
		Code               string  `json:"code"`
		FailingComboIDs    []int64 `json:"failing_combo_ids"`
		FailingModifierIDs []int64 `json:"failing_modifier_ids"`
	}
	if decErr := json.Unmarshal(rec.Body.Bytes(), &resp); decErr != nil {
		t.Fatalf("decode compat error: %v", decErr)
	}
	if resp.Code != "unresolved_item_price" {
		t.Fatalf("code = %q, want unresolved_item_price", resp.Code)
	}
	if len(resp.FailingComboIDs) != 1 || resp.FailingComboIDs[0] != comboB {
		t.Fatalf("failing_combo_ids = %v, want [%d]", resp.FailingComboIDs, comboB)
	}
	if len(resp.FailingModifierIDs) != 1 || resp.FailingModifierIDs[0] != modB {
		t.Fatalf("failing_modifier_ids = %v, want [%d]", resp.FailingModifierIDs, modB)
	}
}
