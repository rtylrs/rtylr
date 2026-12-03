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

var (
	ErrInvalidReleaseVersion = errors.New("release version must be 1 to 100 characters")
	ErrReleaseHasNoTasks     = errors.New("a release needs at least one task that is not released yet")
	ErrReleaseNotFound       = errors.New("release not found")
	// ErrFeatureOff is a switched-off feature's endpoint, answered as not found.
	ErrFeatureOff = errors.New("not found")
)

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
}

// ReleaseTask is a task as a release lists it.
type ReleaseTask struct {
	ID         int64
	Identifier string
	Title      string
	TaskType   string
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
