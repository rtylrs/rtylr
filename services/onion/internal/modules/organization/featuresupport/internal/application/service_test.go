package application

import (
	"context"
	"errors"
	"testing"

	"github.com/voxire/onion/internal/modules/organization/featuresupport/internal/domain"
)

type mockRepo struct {
	flags      []domain.Flag
	targets    map[int64][]domain.Target
	rules      []domain.Rule
	targetsErr error
	rulesErr   error
}

func (m *mockRepo) GetFlag(_ context.Context, key string) (domain.Flag, error) {
	for _, f := range m.flags {
		if f.Key == key {
			return f, nil
		}
	}
	return domain.Flag{}, domain.ErrFlagNotFound
}
func (m *mockRepo) ListFlags(_ context.Context) ([]domain.Flag, error) { return m.flags, nil }
func (m *mockRepo) UpsertFlag(_ context.Context, _ domain.Flag) error  { return nil }
func (m *mockRepo) DeleteFlag(_ context.Context, _ string) error       { return nil }
func (m *mockRepo) GetUserEmail(_ context.Context, _ int64) (string, error) {
	return "", nil
}

func (m *mockRepo) ListTargetsByOwner(_ context.Context, ownerID int64) ([]domain.Target, error) {
	return m.targets[ownerID], m.targetsErr
}

func (m *mockRepo) ListTargetsByKey(_ context.Context, _ string) ([]domain.Target, error) {
	return nil, nil
}
func (m *mockRepo) UpsertTarget(_ context.Context, _ domain.Target) error   { return nil }
func (m *mockRepo) DeleteTarget(_ context.Context, _ string, _ int64) error { return nil }
func (m *mockRepo) ListEnabledRules(_ context.Context) ([]domain.Rule, error) {
	return m.rules, m.rulesErr
}

func (m *mockRepo) ListRulesByKey(_ context.Context, _ string) ([]domain.Rule, error) {
	return m.rules, nil
}
func (m *mockRepo) CreateRule(_ context.Context, _ domain.Rule) (int64, error) { return 1, nil }
func (m *mockRepo) UpdateRule(_ context.Context, _ domain.Rule) error          { return nil }
func (m *mockRepo) DeleteRule(_ context.Context, _ int64) error                { return nil }
func (m *mockRepo) ReplaceRuleConditions(_ context.Context, _ int64, _ []domain.Condition) error {
	return nil
}

func landingFlag(rollout int32) domain.Flag {
	return domain.Flag{Key: LandingFlagKey, Enabled: true, RolloutPercentage: rollout, VariantOn: "b", VariantOff: "a"}
}

func TestMatchCondition(t *testing.T) {
	attrs := map[string]string{"role": "owner", "plan_id": "3", "email": "x@acme.com", "country": "LB"}
	cases := []struct {
		cond domain.Condition
		want bool
	}{
		{domain.Condition{Attribute: "role", Operator: "eq", Value: "owner"}, true},
		{domain.Condition{Attribute: "role", Operator: "eq", Value: "staff"}, false},
		{domain.Condition{Attribute: "role", Operator: "in", Value: "admin,owner"}, true},
		{domain.Condition{Attribute: "role", Operator: "nin", Value: "admin,staff"}, true},
		{domain.Condition{Attribute: "role", Operator: "neq", Value: "owner"}, false},
		{domain.Condition{Attribute: "missing", Operator: "exists", Value: ""}, false},
		{domain.Condition{Attribute: "role", Operator: "exists", Value: ""}, true},
		{domain.Condition{Attribute: "plan_id", Operator: "gte", Value: "3"}, true},
		{domain.Condition{Attribute: "plan_id", Operator: "gt", Value: "3"}, false},
		{domain.Condition{Attribute: "email", Operator: "suffix", Value: "@acme.com"}, true},
		{domain.Condition{Attribute: "email", Operator: "contains", Value: "acme"}, true},
		{domain.Condition{Attribute: "country", Operator: "regex", Value: "^(LB|US)$"}, true},
	}
	for i, c := range cases {
		if got := matchCondition(c.cond, attrs); got != c.want {
			t.Errorf("case %d (%s %s %q): got %v want %v", i, c.cond.Attribute, c.cond.Operator, c.cond.Value, got, c.want)
		}
	}
}

func TestResolve_FullRollout(t *testing.T) {
	s := &Service{repo: &mockRepo{flags: []domain.Flag{landingFlag(100)}}}
	_, variant, _ := s.Resolve(context.Background(), domain.EvalContext{AnonymousID: "anon-1"})
	if variant != "b" {
		t.Errorf("100%% rollout should give variant b, got %q", variant)
	}
}

func TestResolve_ZeroRollout(t *testing.T) {
	s := &Service{repo: &mockRepo{flags: []domain.Flag{landingFlag(0)}}}
	_, variant, _ := s.Resolve(context.Background(), domain.EvalContext{AnonymousID: "anon-1"})
	if variant != "a" {
		t.Errorf("0%% rollout should give control variant a, got %q", variant)
	}
}

func TestResolve_Deterministic(t *testing.T) {
	s := &Service{repo: &mockRepo{flags: []domain.Flag{landingFlag(50)}}}
	_, v1, _ := s.Resolve(context.Background(), domain.EvalContext{AnonymousID: "stable-subject"})
	_, v2, _ := s.Resolve(context.Background(), domain.EvalContext{AnonymousID: "stable-subject"})
	if v1 != v2 {
		t.Errorf("same subject must be sticky: %q vs %q", v1, v2)
	}
}

func TestResolve_PerUserTargetWins(t *testing.T) {
	repo := &mockRepo{
		flags:   []domain.Flag{landingFlag(0)}, // rollout 0 -> would be 'a'
		targets: map[int64][]domain.Target{7: {{FeatureKey: LandingFlagKey, OwnerID: 7, Enabled: true, Variant: "b"}}},
	}
	s := &Service{repo: repo}
	_, variant, _ := s.Resolve(context.Background(), domain.EvalContext{UserID: 7})
	if variant != "b" {
		t.Errorf("per-user target should force variant b, got %q", variant)
	}
}

func TestResolve_RuleByAttribute(t *testing.T) {
	repo := &mockRepo{
		flags: []domain.Flag{landingFlag(0)}, // default would be 'a'
		rules: []domain.Rule{{
			ID: 1, FeatureKey: LandingFlagKey, Variant: "b", RolloutPercentage: 100, Enabled: true,
			Conditions: []domain.Condition{{Attribute: "country", Operator: "eq", Value: "LB"}},
		}},
	}
	s := &Service{repo: repo}
	// matching attribute -> rule serves b
	_, vMatch, _ := s.Resolve(context.Background(), domain.EvalContext{AnonymousID: "z", Attributes: map[string]string{"country": "LB"}})
	if vMatch != "b" {
		t.Errorf("rule should match country=LB and serve b, got %q", vMatch)
	}
	// non-matching -> falls to flag default (a)
	_, vMiss, _ := s.Resolve(context.Background(), domain.EvalContext{AnonymousID: "z", Attributes: map[string]string{"country": "US"}})
	if vMiss != "a" {
		t.Errorf("rule should not match country=US, expected control a, got %q", vMiss)
	}
}

func TestIsEnabledFor(t *testing.T) {
	ctx := context.Background()
	flag := domain.Flag{Key: "app.flow.previews", Enabled: false, RolloutPercentage: 0}
	repo := &mockRepo{flags: []domain.Flag{flag}}
	s := &Service{repo: repo}

	if !s.IsEnabledFor(ctx, "app.flow.unknown", 5, 7, true) || s.IsEnabledFor(ctx, "app.flow.unknown", 5, 7, false) {
		t.Fatal("a key with no row must return the default")
	}
	if s.IsEnabledFor(ctx, "app.flow.previews", 5, 7, true) {
		t.Fatal("a switched-off flag must be off whatever the default")
	}

	// An admin targets one user: on for them only, even with the switch off.
	repo.targets = map[int64][]domain.Target{7: {{FeatureKey: "app.flow.previews", OwnerID: 7, Enabled: true}}}
	if !s.IsEnabledFor(ctx, "app.flow.previews", 5, 7, false) || s.IsEnabledFor(ctx, "app.flow.previews", 5, 8, false) {
		t.Fatal("a per-user target must apply to that user only")
	}

	// A rule on business_id turns it on for one business, users and webhooks alike.
	repo.flags = []domain.Flag{{Key: "app.flow.previews", Enabled: true, RolloutPercentage: 0}}
	repo.rules = []domain.Rule{{
		ID: 1, FeatureKey: "app.flow.previews", RolloutPercentage: 100, Enabled: true,
		Conditions: []domain.Condition{{Attribute: "business_id", Operator: "eq", Value: "5"}},
	}}
	if !s.IsEnabledFor(ctx, "app.flow.previews", 5, 8, false) || !s.IsEnabledFor(ctx, "app.flow.previews", 5, 0, false) {
		t.Fatal("a business rule must turn the flag on for that business")
	}
	if s.IsEnabledFor(ctx, "app.flow.previews", 6, 8, false) {
		t.Fatal("a business rule must not reach another business")
	}
}

func TestEnabledForReportsALookupItCouldNotMake(t *testing.T) {
	ctx := context.Background()
	repo := &mockRepo{
		flags: []domain.Flag{{Key: "app.pos.register", Enabled: true, RolloutPercentage: 0}},
		rules: []domain.Rule{{
			ID: 1, FeatureKey: "app.pos.register", RolloutPercentage: 100, Enabled: true,
			Conditions: []domain.Condition{{Attribute: "business_id", Operator: "eq", Value: "5"}},
		}},
	}
	s := &Service{repo: repo}

	if on, err := s.EnabledFor(ctx, "app.pos.register", 5, 0); err != nil || !on {
		t.Fatalf("business 5: on %v err %v, want on", on, err)
	}
	if on, err := s.EnabledFor(ctx, "app.pos.register", 6, 0); err != nil || on {
		t.Fatalf("business 6: on %v err %v, want off", on, err)
	}
	if on, err := s.EnabledFor(ctx, "app.pos.unknown", 5, 0); err != nil || on {
		t.Fatalf("a key with no row: on %v err %v, want off without an error", on, err)
	}

	// The rules cannot be read: the business's rule would turn the flag on, so
	// "off" would be a guess. IsEnabledFor still degrades to the rollout.
	repo.rulesErr = errors.New("rules unavailable")
	s = &Service{repo: repo}
	if _, err := s.EnabledFor(ctx, "app.pos.register", 7, 0); err == nil {
		t.Fatal("unreadable rules must be an error")
	}
	// With the flag rolled out to everyone, degrading reads "on"; failing
	// would fall back to the default, "off".
	repo.flags = []domain.Flag{{Key: "app.pos.register", Enabled: true, RolloutPercentage: 100}}
	s = &Service{repo: repo}
	if !s.IsEnabledFor(ctx, "app.pos.register", 8, 0, false) {
		t.Fatal("IsEnabledFor must keep degrading to the flag rollout")
	}

	repo.rulesErr, repo.targetsErr = nil, errors.New("targets unavailable")
	s = &Service{repo: repo}
	if _, err := s.EnabledFor(ctx, "app.pos.register", 9, 3); err == nil {
		t.Fatal("unreadable targets must be an error")
	}
	if !s.IsEnabledFor(ctx, "app.pos.register", 9, 3, false) {
		t.Fatal("IsEnabledFor must keep degrading when targets are unreadable")
	}
}
