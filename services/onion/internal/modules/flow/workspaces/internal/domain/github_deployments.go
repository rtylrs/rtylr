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
	// SourceUpdatedAt is the bot comment's own edit time: an older edit
	// delivered late never overwrites a newer one.
	SourceUpdatedAt *time.Time
}

// GitHubCommentDeletion removes the previews a deleted bot comment posted.
type GitHubCommentDeletion struct {
	RepositoryID int64
	CommentID    int64
	PRNumber     int64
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

// PreviewLink is a preview URL a hosting bot posted, with the state its
// comment gives it.
type PreviewLink struct {
	Environment string
	URL         string
	Host        string
	State       string
}

// previewBot is a hosting provider's GitHub bot and the only domain its
// preview links may be on.
type previewBot struct {
	name string
	// host matches itself and its subdomains.
	host string
	// path, when set, must appear in the link's path.
	paths []string
}

// previewBots allowlists the bots whose comments carry previews. Other bots
// (github-actions posts whatever a workflow says, review bots echo people)
// and people are never read, and each bot is bound to its provider's domain.
var previewBots = map[string]previewBot{
	"vercel[bot]":                       {name: "Vercel", host: "vercel.app"},
	"netlify[bot]":                      {name: "Netlify", host: "netlify.app"},
	"cloudflare-workers-and-pages[bot]": {name: "Cloudflare Pages", host: "pages.dev"},
	"expo[bot]":                         {name: "Expo", host: "expo.dev", paths: []string{"/builds/", "/preview/"}},
}

// IsPreviewBot reports whether a comment author is an allowlisted hosting bot.
func IsPreviewBot(login string) bool {
	_, ok := previewBots[login]
	return ok
}

var commentURL = regexp.MustCompile(`https?://[^\s<>()\[\]"'|*` + "`" + `]+`)

// ParsePreviewComment returns the preview links an allowlisted hosting bot
// posted, one per host. A link off the bot's own domain, or not a valid web
// URL, is ignored. Each link's state is read from its own line when the line
// says one (Vercel lists every project in a table row), else from the whole
// comment (Netlify and Cloudflare put the status on another line). URLs are
// removed before reading, so a branch named "fix/error-toast" is not a
// failure.
func ParsePreviewComment(login, body string) []PreviewLink {
	bot, ok := previewBots[login]
	if !ok {
		return nil
	}
	overall := commentState(body)
	var links []PreviewLink
	seen := map[string]bool{}
	for _, line := range strings.Split(body, "\n") {
		for _, raw := range commentURL.FindAllString(line, -1) {
			normalized, ok := WebURL(strings.TrimRight(raw, ".,;:!"))
			if !ok {
				continue
			}
			u, err := url.Parse(normalized)
			if err != nil {
				continue
			}
			host := strings.ToLower(u.Hostname())
			if !onHost(host, bot.host) || !hasAnyPath(u.Path, bot.paths) || seen[host] {
				continue
			}
			seen[host] = true
			state := lineState(line)
			if state == "" {
				state = overall
			}
			links = append(links, PreviewLink{Environment: bot.name, URL: normalized, Host: host, State: state})
		}
	}
	return links
}

func onHost(host, domain string) bool {
	return host == domain || strings.HasSuffix(host, "."+domain)
}

func hasAnyPath(path string, wanted []string) bool {
	if len(wanted) == 0 {
		return true
	}
	for _, w := range wanted {
		if strings.Contains(path, w) {
			return true
		}
	}
	return false
}

var (
	failedWords   = map[string]bool{"failed": true, "failure": true, "error": true, "errored": true, "canceled": true, "cancelled": true}
	buildingWords = map[string]bool{"building": true, "processing": true, "queued": true, "pending": true}
	readyWords    = map[string]bool{"ready": true, "successful": true, "success": true, "deployed": true}
	wordSplit     = regexp.MustCompile(`[^\p{L}\p{N}]+`)
)

// lineState reads one line's state from whole words and status emoji, with
// its URLs removed; "" when the line names none. Failure wins over building,
// which wins over ready.
func lineState(line string) string {
	text := strings.ToLower(commentURL.ReplaceAllString(line, " "))
	failed, building, ready := strings.Contains(text, "❌"), strings.ContainsAny(text, "⏳🔄"), strings.Contains(text, "✅")
	for _, w := range wordSplit.Split(text, -1) {
		failed = failed || failedWords[w]
		building = building || buildingWords[w]
		ready = ready || readyWords[w]
	}
	if strings.Contains(text, "in progress") {
		building = true
	}
	switch {
	case failed:
		return DeploymentFailed
	case building:
		return DeploymentBuilding
	case ready:
		return DeploymentReady
	}
	return ""
}

// commentState is lineState over the whole comment, ready when it names
// nothing. "Deploying" is not a building word: Cloudflare's heading says
// "Deploying with Cloudflare Pages" whatever the outcome.
func commentState(body string) string {
	if state := lineState(strings.ReplaceAll(body, "\n", " ")); state != "" {
		return state
	}
	return DeploymentReady
}
