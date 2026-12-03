package domain

import (
	"net/url"
	"regexp"
	"strings"
	"time"
)

// Deployments and preview links from GitHub (T-377): deployment and
// deployment_status deliveries, and preview URLs that hosting bots post as
// pull request comments.

// Deployment states, as Flow shows them.
const (
	DeploymentBuilding = "building"
	DeploymentReady    = "ready"
	DeploymentFailed   = "failed"
	// DeploymentInactive is a deployment a newer one replaced.
	DeploymentInactive = "inactive"
)

// Where a deployment row came from.
const (
	DeploymentSourceGitHub = "deployment"
	DeploymentSourceBot    = "comment"
)

// GitHubDeploymentUpdate is one deployment or bot-posted preview, keyed by
// ExternalID within its repository.
type GitHubDeploymentUpdate struct {
	RepositoryID int64
	ExternalID   string
	Source       string
	// SHA and Ref come from a GitHub deployment; PRNumber from a bot comment.
	SHA         string
	Ref         string
	PRNumber    int64
	Environment string
	Production  bool
	// State is empty when the delivery does not change it.
	State  string
	URL    string
	LogURL string
}

// GitHubPreview is a stored preview environment of a pull request.
type GitHubPreview struct {
	Environment string
	URL         string
	LogURL      string
	State       string
	Source      string
	UpdatedAt   time.Time
}

// GitHubDeploymentState maps a GitHub deployment status to a Flow state.
// Unknown states return "".
func GitHubDeploymentState(state string) string {
	switch state {
	case "queued", "pending", "in_progress":
		return DeploymentBuilding
	case "success":
		return DeploymentReady
	case "failure", "error":
		return DeploymentFailed
	case "inactive":
		return DeploymentInactive
	}
	return ""
}

var productionEnvironments = map[string]bool{"production": true, "prod": true, "live": true}

// IsProductionEnvironment reports whether a deployment targets production:
// GitHub's flag, or an environment named like production.
func IsProductionEnvironment(name string, flagged bool) bool {
	return flagged || productionEnvironments[strings.ToLower(strings.TrimSpace(name))]
}

// PreviewLink is a preview URL found in a bot comment.
type PreviewLink struct {
	Environment string
	URL         string
}

// previewHosts maps a hosting provider's preview domain to the name Flow
// shows for it.
var previewHosts = []struct {
	suffix, name string
}{
	{".vercel.app", "Vercel"},
	{".netlify.app", "Netlify"},
	{".pages.dev", "Cloudflare Pages"},
	{"expo.dev", "Expo"},
}

// Dashboards and code hosts link to themselves in bot comments; they are never
// the preview.
var notPreviewHosts = []string{
	"github.com", "vercel.com", "app.netlify.com", "dash.cloudflare.com", "githubusercontent.com",
}

var commentURL = regexp.MustCompile(`https://[^\s<>()\[\]"'|*` + "`" + `]+`)

// ParsePreviewComment finds the preview links a hosting bot posted in a pull
// request comment, and the state the comment reports. Known hosts are matched
// anywhere; another host counts only on a line that says "preview".
func ParsePreviewComment(body string) ([]PreviewLink, string) {
	var links []PreviewLink
	seen := map[string]bool{}
	for _, line := range strings.Split(body, "\n") {
		mentionsPreview := strings.Contains(strings.ToLower(line), "preview")
		for _, raw := range commentURL.FindAllString(line, -1) {
			raw = strings.TrimRight(raw, ".,;:!")
			u, err := url.Parse(raw)
			if err != nil || u.Host == "" || seen[raw] {
				continue
			}
			host := strings.ToLower(u.Hostname())
			if hostMatchesAny(host, notPreviewHosts) {
				continue
			}
			env := previewProvider(host)
			if env == "" {
				if !mentionsPreview {
					continue
				}
				env = host
			}
			if env == "Expo" && !strings.Contains(u.Path, "/builds/") && !strings.Contains(u.Path, "/preview/") {
				continue
			}
			seen[raw] = true
			links = append(links, PreviewLink{Environment: env, URL: raw})
		}
	}
	if len(links) == 0 {
		return nil, ""
	}
	return links, commentState(body)
}

func previewProvider(host string) string {
	for _, h := range previewHosts {
		if strings.HasSuffix(host, h.suffix) || host == strings.TrimPrefix(h.suffix, ".") {
			return h.name
		}
	}
	return ""
}

func hostMatchesAny(host string, hosts []string) bool {
	for _, h := range hosts {
		if host == h || strings.HasSuffix(host, "."+h) {
			return true
		}
	}
	return false
}

// commentState reads the state from the words and emoji hosting bots use:
// Vercel's "Ready"/"Building"/"Error", Netlify's "ready!"/"processing"/
// "failed", Cloudflare's "Deploy successful!"/"Building". Failure wins over
// building, which wins over ready, so a comment covering several projects
// shows the worst of them. "Deploying" is not a building signal: Cloudflare's
// heading says "Deploying with Cloudflare Pages" whatever the outcome, and
// Netlify's ready comment has a 🔨 row.
func commentState(body string) string {
	b := strings.ToLower(body)
	switch {
	case containsAny(b, "failed", "error", "❌"):
		return DeploymentFailed
	case containsAny(b, "building", "processing", "in progress", "queued", "⏳", "🔄"):
		return DeploymentBuilding
	}
	return DeploymentReady
}

func containsAny(s string, subs ...string) bool {
	for _, sub := range subs {
		if strings.Contains(s, sub) {
			return true
		}
	}
	return false
}
