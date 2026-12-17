package cacher

import (
	"bytes"
	"context"
	"log/slog"
	"os"
	"path"
	"strings"
	"testing"
	"time"

	"github.com/redis/go-redis/v9"

	"github.com/voxire/onion/internal/platform/logger"
)

type patternRow struct {
	Value string
}

type patternPage[T any] struct {
	Items []T
}

// patternCase drives one cached type through a typed wildcard clear.
type patternCase struct {
	name       string
	put        func(ctx context.Context, key string)
	has        func(ctx context.Context, key string) bool
	clearScope func(ctx context.Context, pattern string) int
	clearCache func(ctx context.Context, pattern string) int
}

func newPatternCase[M any](name string, value M, options ...ClientOption) patternCase {
	cache := Of[M]()
	return patternCase{
		name: name,
		put: func(ctx context.Context, key string) {
			cache.Put(ctx, key, value, append(options, WithExpiry(ctx, time.Minute))...)
		},
		has: func(ctx context.Context, key string) bool {
			_, found := cache.Get(ctx, key, options...)
			return found
		},
		clearScope: func(ctx context.Context, pattern string) int {
			return InvalidateTypedScope[M](ctx, pattern)
		},
		clearCache: func(ctx context.Context, pattern string) int {
			return cache.DeleteByPattern(ctx, []string{pattern})
		},
	}
}

func patternCases(options ...ClientOption) []patternCase {
	row := patternRow{Value: "cached"}
	return []patternCase{
		newPatternCase("plain", row, options...),
		newPatternCase("list", []patternRow{row}, options...),
		newPatternCase("list of pointers", []*patternRow{&row}, options...),
		newPatternCase("pointer", &row, options...),
		newPatternCase("map", map[string]patternRow{"a": row}, options...),
		newPatternCase("generic", patternPage[patternRow]{Items: []patternRow{row}}, options...),
	}
}

func assertClearsOnlyOwnScope(ctx context.Context, t *testing.T, tc patternCase, clearPattern func(context.Context, string) int) {
	t.Helper()
	own := []string{"pattern_test:1:|p=1|ps=50", "pattern_test:1:draft|p=1|ps=50", "pattern_test:1:|p=2|ps=50"}
	others := []string{"pattern_test:2:|p=1|ps=50", "pattern_test:11:|p=1|ps=50"}
	for _, key := range append(append([]string{}, own...), others...) {
		tc.put(ctx, key)
		if !tc.has(ctx, key) {
			t.Fatalf("expected %q to be cached before the clear", key)
		}
	}

	if deleted := clearPattern(ctx, "pattern_test:1:*"); deleted < len(own) {
		t.Errorf("deleted = %d, want at least %d", deleted, len(own))
	}
	for _, key := range own {
		if tc.has(ctx, key) {
			t.Errorf("%q survived the clear of its own scope", key)
		}
	}
	for _, key := range others {
		if !tc.has(ctx, key) {
			t.Errorf("%q belongs to another business and was cleared", key)
		}
	}
	clearPattern(ctx, "pattern_test:*")
}

func TestTypedPatternClearsEveryKindOfTypeLocally(t *testing.T) {
	ctx := initTestCache(t)
	for _, tc := range patternCases(MemoryOnly()) {
		t.Run(tc.name+"/InvalidateTypedScope", func(t *testing.T) {
			assertClearsOnlyOwnScope(ctx, t, tc, tc.clearScope)
		})
		t.Run(tc.name+"/DeleteByPattern", func(t *testing.T) {
			assertClearsOnlyOwnScope(ctx, t, tc, tc.clearCache)
		})
	}
}

// Redis reads patterns with its own matcher. CACHER_TEST_REDIS_ADDR points this
// test at a disposable Redis, such as the one of the local environment.
func TestTypedPatternClearsEveryKindOfTypeInRedis(t *testing.T) {
	addr := os.Getenv("CACHER_TEST_REDIS_ADDR")
	if addr == "" {
		t.Skip("CACHER_TEST_REDIS_ADDR is not set")
	}
	ctx := initTestCache(t)
	redisClient := redis.NewClient(&redis.Options{Addr: addr, DisableIdentity: true})
	if err := redisClient.Ping(ctx).Err(); err != nil {
		t.Fatalf("ping redis: %v", err)
	}
	previous := redisCacheInstance
	redisCacheInstance = &redisCache{redisCacheCluster: redisClient}
	t.Cleanup(func() {
		redisCacheInstance = previous
		_ = redisClient.Close()
	})

	for _, tc := range patternCases(RemoteOnly()) {
		t.Run(tc.name+"/InvalidateTypedScope", func(t *testing.T) {
			assertClearsOnlyOwnScope(ctx, t, tc, tc.clearScope)
		})
		t.Run(tc.name+"/DeleteByPattern", func(t *testing.T) {
			assertClearsOnlyOwnScope(ctx, t, tc, tc.clearCache)
		})
	}
}

func TestEscapePatternMatchesOnlyTheLiteralText(t *testing.T) {
	for _, literal := range []string{
		"application.VariantPage",
		"[]domain.PurchaseOrder",
		"*domain.Order",
		"map[string]domain.Row",
		"application.result[github.com/voxire/onion/internal/domain.Row]",
		`back\slash?`,
	} {
		matched, err := path.Match(escapePattern(literal), literal)
		if err != nil || !matched {
			t.Errorf("escapePattern(%q) = %q does not match its own text: %v, %v", literal, escapePattern(literal), matched, err)
		}
	}
	if matched, _ := path.Match(escapePattern("*domain.Order"), "[]*domain.Order"); matched {
		t.Error("the star of a pointer type must not act as a wildcard")
	}
}

func TestDeleteByPatternReportsAnInvalidPatternOnce(t *testing.T) {
	ctx := initTestCache(t)
	var logs bytes.Buffer
	ctx = logger.WithLogger(ctx, slog.New(slog.NewTextHandler(&logs, nil)))
	cache := OfWithNamespace[string]("test-invalid-pattern")
	for _, key := range []string{"a", "b", "c"} {
		cache.Put(ctx, key, "cached", MemoryOnly(), WithExpiry(ctx, time.Minute))
	}

	if deleted := GetInMemoryCache(ctx).DeleteByPattern(ctx, "[]broken:*"); deleted != 0 {
		t.Fatalf("deleted = %d, want 0", deleted)
	}
	if got := strings.Count(logs.String(), "Invalid memory cache delete pattern"); got != 1 {
		t.Fatalf("invalid pattern was logged %d times, want once:\n%s", got, logs.String())
	}
	if !strings.Contains(logs.String(), "level=ERROR") {
		t.Fatalf("invalid pattern must be logged as an error:\n%s", logs.String())
	}
}

func TestDeleteByPatternReportsAnInvalidPatternOnAnEmptyCache(t *testing.T) {
	ctx := initTestCache(t)
	var logs bytes.Buffer
	ctx = logger.WithLogger(ctx, slog.New(slog.NewTextHandler(&logs, nil)))

	GetInMemoryCache(ctx).DeleteByPattern(ctx, "[]broken:*")
	if !strings.Contains(logs.String(), "Invalid memory cache delete pattern") {
		t.Fatal("an invalid pattern passed in silence because the cache was empty")
	}
}
