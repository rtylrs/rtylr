package posoperator

import (
	"context"
	"net/http"
	"net/http/httptest"
	"testing"
)

func TestHeaderMiddlewareCarriesTheToken(t *testing.T) {
	cases := []struct {
		name   string
		header string
		want   string
	}{
		{name: "sent", header: "  abc.def.ghi ", want: "abc.def.ghi"},
		{name: "absent", header: "", want: ""},
		{name: "blank", header: "   ", want: ""},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			var got string
			handler := HeaderMiddleware(http.HandlerFunc(func(_ http.ResponseWriter, r *http.Request) {
				got = TokenFrom(r.Context())
			}))
			req := httptest.NewRequest(http.MethodGet, "/pos/supplier/v1/suppliers", nil)
			if tc.header != "" {
				req.Header.Set(Header, tc.header)
			}
			handler.ServeHTTP(httptest.NewRecorder(), req)
			if got != tc.want {
				t.Fatalf("TokenFrom = %q, want %q", got, tc.want)
			}
		})
	}
}

func TestBodyOrHeaderPrefersTheBodyAndFallsBackToTheHeader(t *testing.T) {
	withHeader := WithToken(context.Background(), "header-token")
	cases := []struct {
		name string
		ctx  context.Context
		body string
		want string
	}{
		{name: "body wins over header", ctx: withHeader, body: "body-token", want: "body-token"},
		{name: "empty body falls back to header", ctx: withHeader, body: "", want: "header-token"},
		{name: "blank body falls back to header", ctx: withHeader, body: "   ", want: "header-token"},
		{name: "body alone", ctx: context.Background(), body: " body-token ", want: "body-token"},
		{name: "neither", ctx: context.Background(), body: "", want: ""},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			if got := BodyOrHeader(tc.ctx, tc.body); got != tc.want {
				t.Fatalf("BodyOrHeader = %q, want %q", got, tc.want)
			}
		})
	}
}
