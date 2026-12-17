package domain

import (
	"errors"
	"regexp"
	"strings"
	"time"
	"unicode"
	"unicode/utf8"
)

// Releases (T-378): what shipped to production, and when.

// Where a release came from.
const (
	ReleaseSourceDeployment = "deployment"
	ReleaseSourceTag        = "release"
	ReleaseSourceManual     = "manual"
)

// MaxReleaseVersionLength matches flow_releases.version.
const MaxReleaseVersionLength = 100

// MaxReleaseURLLength matches flow_releases.url.
const MaxReleaseURLLength = 500

var (
	ErrInvalidReleaseVersion = errors.New("release version must be 1 to 100 characters")
	ErrReleaseHasNoTasks     = errors.New("a release needs at least one task that is not released yet")
	ErrReleaseNotFound       = errors.New("release not found")
	// ErrFeatureOff is a switched-off feature's endpoint, answered as not found.
	ErrFeatureOff       = errors.New("not found")
	ErrInvalidChangelog = errors.New("a changelog is at most 20000 characters, in English or Arabic")
)

// MaxChangelogLength bounds each saved changelog version, in characters.
const MaxChangelogLength = 20000

// ChangelogLanguages are the languages a changelog is written in.
var ChangelogLanguages = map[string]bool{"en": true, "ar": true}

// ValidateChangelog checks a changelog before it is saved.
func ValidateChangelog(internal, client, language string) error {
	if !ChangelogLanguages[language] ||
		utf8.RuneCountInString(internal) > MaxChangelogLength || utf8.RuneCountInString(client) > MaxChangelogLength {
		return ErrInvalidChangelog
	}
	return nil
}

// Release is a shipped version of a project with the tasks it included.
type Release struct {
	ID          int64
	ProjectID   int64
	Version     string
	Source      string
	Environment string
	URL         string
	ReleasedAt  time.Time
	CreatedBy   int64
	Tasks       []ReleaseTask
	// ChangelogUpdatedAt is when a changelog was last saved (T-382), or nil.
	// The texts are read on their own, with ReleaseChangelog.
	ChangelogUpdatedAt *time.Time
}

// ReleaseChangelog is a release's saved changelog (T-382).
type ReleaseChangelog struct {
	ProjectID int64
	Internal  string
	Client    string
	Language  string
	UpdatedAt *time.Time
	// InternalVisible says whether the caller may read the internal version,
	// which is withheld from anyone below project member.
	InternalVisible bool
}

// ReleaseTask is a task as a release lists it.
type ReleaseTask struct {
	ID         int64
	Identifier string
	Title      string
	TaskType   string
	// InternalOnly leaves the task out of the client changelog (T-382).
	InternalOnly bool
	// PullRequests are the task's linked PR refs (owner/repo#n) and URLs.
	PullRequests []ReleasePullRequest
}

// ReleasePullRequest is a linked PR of a released task.
type ReleasePullRequest struct {
	Ref string
	URL string
}

// GitHubReleaseUpdate is a production deployment or a published GitHub
// release that marks a repository's merged work as released.
type GitHubReleaseUpdate struct {
	RepositoryID int64
	// ExternalID is "deployment:<id>" or "release:<id>", so a redelivery
	// or a second success for the same deployment reuses the release.
	ExternalID  string
	Source      string
	Version     string
	Environment string
	URL         string
	ReleasedAt  time.Time
	// PRNumbers are the repository's pull requests the deploy or tag
	// contains: merged before it started and, when GitHub can be asked, with
	// their merge commit an ancestor of what shipped. Only their tasks are
	// released; none means nothing is.
	PRNumbers []int64
}

// MergedPullRequest is a merged pull request with linked tasks not released
// yet, a candidate for the next release of its repository.
type MergedPullRequest struct {
	Number         int64
	MergeCommitSHA string
}

// MaxReleaseCandidates caps how many pull requests one deploy checks with
// GitHub; older candidates wait for the next deploy or Mark released.
const MaxReleaseCandidates = 50

const (
	// ReleaseCheckConcurrency is how many of them are checked at a time.
	ReleaseCheckConcurrency = 10
	// ReleaseCheckBudget bounds the checks of one deploy. GitHub drops a
	// delivery that is not answered within 10 seconds.
	ReleaseCheckBudget = 6 * time.Second
)

var (
	versionLike = regexp.MustCompile(`^v?\d+(\.\d+)*([-+][0-9A-Za-z.-]+)?$`)
	// dateLike is the name a deploy with neither a version nor a commit gets.
	dateLike = regexp.MustCompile(`^\d{4}-\d{2}-\d{2}$`)
)

// ReleaseVersionFromDeployment names a production deployment: its ref when
// the ref is a version tag (v1.4, 2.0.1), else the short commit, else the
// date.
func ReleaseVersionFromDeployment(ref, sha string, at time.Time) string {
	ref = strings.TrimPrefix(strings.TrimSpace(ref), "refs/tags/")
	if versionLike.MatchString(ref) {
		return ref
	}
	if len(sha) >= 7 {
		return sha[:7]
	}
	return at.UTC().Format("2006-01-02")
}

// IsVersionName reports whether a release is named after a version (v1.4,
// 2.0.1) rather than a commit or a date, so the portal can say "Released in
// v1.4" or "Live 14 Nov" without guessing.
func IsVersionName(name string) bool {
	name = strings.TrimPrefix(strings.TrimSpace(name), "refs/tags/")
	return versionLike.MatchString(name) && !dateLike.MatchString(name)
}

// ReleaseURL is a deploy's or tag's link as a release stores it. One that is
// not a web URL or is too long is left out, so it never costs the release.
func ReleaseURL(raw string) string {
	link, ok := WebURL(raw)
	if !ok || utf8.RuneCountInString(link) > MaxReleaseURLLength {
		return ""
	}
	return link
}

// NormalizeReleaseVersion trims a typed version and checks its length. A
// version is one line: control characters and line breaks are refused.
func NormalizeReleaseVersion(version string) (string, error) {
	version = strings.TrimSpace(version)
	if version == "" || utf8.RuneCountInString(version) > MaxReleaseVersionLength ||
		strings.IndexFunc(version, unicode.IsControl) >= 0 {
		return "", ErrInvalidReleaseVersion
	}
	return version, nil
}
