package infrastructure

import (
	"context"
	"encoding/json"
	"fmt"
	"io"
	"net/http"
	"net/url"
	"time"
)

// openERAPIEndpoint serves free daily market rates for about 160 currencies,
// quoted as how much of each one unit of the base buys.
const openERAPIEndpoint = "https://open.er-api.com/v6/latest/"

// OpenERAPI reads the latest daily rates from open.er-api.com.
type OpenERAPI struct {
	client   *http.Client
	endpoint string
}

func NewOpenERAPI() *OpenERAPI {
	return &OpenERAPI{client: &http.Client{Timeout: 20 * time.Second}, endpoint: openERAPIEndpoint}
}

// Latest returns the published rate of every currency against base, as the
// decimal text the source sent, so no digit passes through a float.
func (s *OpenERAPI) Latest(ctx context.Context, base string) (map[string]string, error) {
	req, err := http.NewRequestWithContext(ctx, http.MethodGet, s.endpoint+url.PathEscape(base), nil)
	if err != nil {
		return nil, err
	}
	req.Header.Set("Accept", "application/json")
	resp, err := s.client.Do(req)
	if err != nil {
		return nil, fmt.Errorf("rate source: %w", err)
	}
	defer func() { _ = resp.Body.Close() }()
	if resp.StatusCode != http.StatusOK {
		return nil, fmt.Errorf("rate source answered %d for %s", resp.StatusCode, base)
	}
	var body struct {
		Result    string                 `json:"result"`
		ErrorType string                 `json:"error-type"`
		Rates     map[string]json.Number `json:"rates"`
	}
	decoder := json.NewDecoder(io.LimitReader(resp.Body, 1<<20))
	decoder.UseNumber()
	if err := decoder.Decode(&body); err != nil {
		return nil, fmt.Errorf("rate source sent an unreadable reply for %s: %w", base, err)
	}
	if body.Result != "success" {
		return nil, fmt.Errorf("rate source refused %s: %s", base, body.ErrorType)
	}
	out := make(map[string]string, len(body.Rates))
	for code, rate := range body.Rates {
		out[code] = rate.String()
	}
	return out, nil
}
