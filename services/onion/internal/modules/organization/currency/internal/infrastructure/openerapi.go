package infrastructure

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net/http"
	"net/url"
	"strings"
	"time"

	"github.com/voxire/onion/internal/modules/organization/currency/internal/domain"
)

// openERAPIEndpoint serves free daily market rates for about 160 currencies,
// quoted as how much of each one unit of the base buys.
const openERAPIEndpoint = "https://open.er-api.com/v6/latest/"

// OpenERAPI reads the latest daily rates from open.er-api.com.
type OpenERAPI struct {
	client     *http.Client
	endpoint   string
	retryDelay time.Duration
}

func NewOpenERAPI() *OpenERAPI {
	return &OpenERAPI{client: &http.Client{Timeout: 20 * time.Second}, endpoint: openERAPIEndpoint, retryDelay: 5 * time.Second}
}

// transientError marks a failure worth one more try: the network, a timeout,
// an unreadable reply, a 429 or a 5xx.
type transientError struct{ err error }

func (e transientError) Error() string { return e.err.Error() }
func (e transientError) Unwrap() error { return e.err }

// Latest returns the published rate of every currency against base, as the
// decimal text the source sent, so no digit passes through a float. A
// temporary failure is tried once more. A base the source refuses outright
// comes back as domain.ErrBaseRefused.
func (s *OpenERAPI) Latest(ctx context.Context, base string) (map[string]string, error) {
	rates, err := s.fetch(ctx, base)
	var first transientError
	if !errors.As(err, &first) {
		return rates, err
	}
	select {
	case <-ctx.Done():
		return nil, ctx.Err()
	case <-time.After(s.retryDelay):
	}
	rates, err = s.fetch(ctx, base)
	var again transientError
	if errors.As(err, &again) {
		return nil, again.err
	}
	return rates, err
}

func (s *OpenERAPI) fetch(ctx context.Context, base string) (map[string]string, error) {
	req, err := http.NewRequestWithContext(ctx, http.MethodGet, s.endpoint+url.PathEscape(base), nil)
	if err != nil {
		return nil, err
	}
	req.Header.Set("Accept", "application/json")
	resp, err := s.client.Do(req)
	if err != nil {
		return nil, transient(fmt.Errorf("rate source for %s: %w", base, err))
	}
	defer func() { _ = resp.Body.Close() }()
	if resp.StatusCode == http.StatusTooManyRequests || resp.StatusCode >= http.StatusInternalServerError {
		return nil, transient(fmt.Errorf("rate source answered %d for %s", resp.StatusCode, base))
	}
	if resp.StatusCode != http.StatusOK {
		return nil, fmt.Errorf("rate source answered %d for %s", resp.StatusCode, base)
	}
	var body struct {
		Result    string                 `json:"result"`
		ErrorType string                 `json:"error-type"`
		BaseCode  string                 `json:"base_code"`
		Rates     map[string]json.Number `json:"rates"`
	}
	decoder := json.NewDecoder(io.LimitReader(resp.Body, 1<<20))
	decoder.UseNumber()
	if err := decoder.Decode(&body); err != nil {
		return nil, transient(fmt.Errorf("rate source sent an unreadable reply for %s: %w", base, err))
	}
	// Only "unsupported-code" says this base will never be served. Any other
	// non-success reply (a quota or account error, or a reply with no result)
	// is a source problem and fails the run.
	if body.Result == "error" && body.ErrorType == "unsupported-code" {
		return nil, fmt.Errorf("%w: %s", domain.ErrBaseRefused, base)
	}
	if body.Result != "success" {
		return nil, fmt.Errorf("rate source refused %s: result %q, error %q", base, body.Result, body.ErrorType)
	}
	// Every rate is stored as quoted against base, so a reply for any other
	// base is refused rather than stored under the wrong one.
	if !strings.EqualFold(strings.TrimSpace(body.BaseCode), base) {
		return nil, fmt.Errorf("rate source answered for base %q when asked for %s", body.BaseCode, base)
	}
	out := make(map[string]string, len(body.Rates))
	for code, rate := range body.Rates {
		out[code] = rate.String()
	}
	return out, nil
}

func transient(err error) error {
	return transientError{err: err}
}
