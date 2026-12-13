package posoperator

import (
	"context"
	"net/http"
	"strings"
)

// Header carries the PIN employee token on Register reads, which have no
// request body to put it in. Its name contains "token", so the request logger
// redacts it like any other credential.
const Header = "X-POS-Operator-Token"

type tokenCtxKey struct{}

// HeaderMiddleware copies the operator token header into the request context,
// where TokenFrom finds it. It authorizes nothing by itself: a handler passes
// the token to Gate.Authorize.
func HeaderMiddleware(next http.Handler) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if token := strings.TrimSpace(r.Header.Get(Header)); token != "" {
			r = r.WithContext(context.WithValue(r.Context(), tokenCtxKey{}, token))
		}
		next.ServeHTTP(w, r)
	})
}

// TokenFrom returns the operator token the request sent in Header, or "".
func TokenFrom(ctx context.Context) string {
	token, _ := ctx.Value(tokenCtxKey{}).(string)
	return token
}

// WithToken returns a context carrying the token, as HeaderMiddleware would.
// Tests use it to call a handler directly.
func WithToken(ctx context.Context, token string) context.Context {
	return context.WithValue(ctx, tokenCtxKey{}, token)
}

// BodyOrHeader returns the PIN employee token a Register request sent in its
// body, or the one in Header when the body has none, so a request that carries
// the token either way is judged by it.
func BodyOrHeader(ctx context.Context, bodyToken string) string {
	if token := strings.TrimSpace(bodyToken); token != "" {
		return token
	}
	return TokenFrom(ctx)
}
