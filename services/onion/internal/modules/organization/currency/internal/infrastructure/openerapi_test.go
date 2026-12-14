package infrastructure

import (
	"context"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
)

func serve(t *testing.T, status int, body string) *OpenERAPI {
	t.Helper()
	server := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.URL.Path != "/USD" {
			t.Errorf("asked for %s", r.URL.Path)
		}
		w.WriteHeader(status)
		_, _ = w.Write([]byte(body))
	}))
	t.Cleanup(server.Close)
	return &OpenERAPI{client: server.Client(), endpoint: server.URL + "/"}
}

func TestLatestKeepsTheRatesAsTheirDecimalText(t *testing.T) {
	src := serve(t, http.StatusOK, `{"result":"success","base_code":"USD","rates":{"USD":1,"LBP":89500,"KWD":0.307531,"VND":2.5385e4}}`)
	rates, err := src.Latest(context.Background(), "USD")
	if err != nil {
		t.Fatal(err)
	}
	if rates["LBP"] != "89500" || rates["KWD"] != "0.307531" || rates["VND"] != "2.5385e4" {
		t.Fatalf("got %v", rates)
	}
}

func TestLatestReportsARefusalOrAFailure(t *testing.T) {
	for name, src := range map[string]*OpenERAPI{
		"refused":    serve(t, http.StatusOK, `{"result":"error","error-type":"unsupported-code"}`),
		"server":     serve(t, http.StatusBadGateway, `bad gateway`),
		"unreadable": serve(t, http.StatusOK, `{"result":`),
	} {
		if _, err := src.Latest(context.Background(), "USD"); err == nil || !strings.Contains(err.Error(), "USD") {
			t.Fatalf("%s: got %v", name, err)
		}
	}
}
