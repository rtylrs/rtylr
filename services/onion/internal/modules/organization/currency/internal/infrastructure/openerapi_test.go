package infrastructure

import (
	"context"
	"errors"
	"net/http"
	"net/http/httptest"
	"strings"
	"sync/atomic"
	"testing"

	"github.com/voxire/onion/internal/modules/organization/currency/internal/domain"
)

// serve answers each request with the next reply, repeating the last one.
func serve(t *testing.T, replies ...[2]string) (*OpenERAPI, *atomic.Int32) {
	t.Helper()
	var calls atomic.Int32
	server := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.URL.Path != "/USD" {
			t.Errorf("asked for %s", r.URL.Path)
		}
		n := int(calls.Add(1)) - 1
		if n >= len(replies) {
			n = len(replies) - 1
		}
		status := http.StatusOK
		if replies[n][0] != "200" {
			status = http.StatusBadGateway
			if replies[n][0] == "429" {
				status = http.StatusTooManyRequests
			}
			if replies[n][0] == "404" {
				status = http.StatusNotFound
			}
		}
		w.WriteHeader(status)
		_, _ = w.Write([]byte(replies[n][1]))
	}))
	t.Cleanup(server.Close)
	return &OpenERAPI{client: server.Client(), endpoint: server.URL + "/"}, &calls
}

const usdReply = `{"result":"success","base_code":"USD","rates":{"USD":1,"LBP":89500,"KWD":0.307531,"VND":2.5385e4}}`

func TestLatestKeepsTheRatesAsTheirDecimalText(t *testing.T) {
	src, _ := serve(t, [2]string{"200", usdReply})
	rates, err := src.Latest(context.Background(), "USD")
	if err != nil {
		t.Fatal(err)
	}
	if rates["LBP"] != "89500" || rates["KWD"] != "0.307531" || rates["VND"] != "2.5385e4" {
		t.Fatalf("got %v", rates)
	}
}

func TestLatestRefusesRatesQuotedAgainstAnotherBase(t *testing.T) {
	src, _ := serve(t, [2]string{"200", `{"result":"success","base_code":"EUR","rates":{"LBP":96557}}`})
	if _, err := src.Latest(context.Background(), "USD"); err == nil || !strings.Contains(err.Error(), "EUR") {
		t.Fatalf("got %v", err)
	}
}

func TestLatestTriesATemporaryFailureOnceMore(t *testing.T) {
	for _, first := range []string{"502", "429"} {
		src, calls := serve(t, [2]string{first, "busy"}, [2]string{"200", usdReply})
		rates, err := src.Latest(context.Background(), "USD")
		if err != nil || rates["LBP"] != "89500" || calls.Load() != 2 {
			t.Fatalf("%s then success: %v %v after %d calls", first, rates, err, calls.Load())
		}
	}
	src, calls := serve(t, [2]string{"502", "down"})
	if _, err := src.Latest(context.Background(), "USD"); err == nil || errors.Is(err, domain.ErrBaseRefused) || calls.Load() != 2 {
		t.Fatalf("still down: %v after %d calls", err, calls.Load())
	}
}

func TestLatestReportsARefusedBaseWithoutRetrying(t *testing.T) {
	src, calls := serve(t, [2]string{"200", `{"result":"error","error-type":"unsupported-code"}`})
	if _, err := src.Latest(context.Background(), "USD"); !errors.Is(err, domain.ErrBaseRefused) || calls.Load() != 1 {
		t.Fatalf("got %v after %d calls", err, calls.Load())
	}
	for _, reply := range []string{`{"result":"error","error-type":"quota-reached"}`, `{"rates":{"LBP":89500}}`} {
		src, calls := serve(t, [2]string{"200", reply})
		if _, err := src.Latest(context.Background(), "USD"); err == nil || errors.Is(err, domain.ErrBaseRefused) || calls.Load() != 1 {
			t.Fatalf("%s must fail the run once, not skip the base or retry: %v after %d calls", reply, err, calls.Load())
		}
	}
	src, calls = serve(t, [2]string{"404", "no"})
	if _, err := src.Latest(context.Background(), "USD"); err == nil || calls.Load() != 1 {
		t.Fatalf("a 404 must not be retried: %v after %d calls", err, calls.Load())
	}
}
