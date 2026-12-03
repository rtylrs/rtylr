package domain

import (
	"errors"
	"regexp"
	"strings"
	"time"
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
}

var versionLike = regexp.MustCompile(`^v?\d+(\.\d+)*([-+][0-9A-Za-z.-]+)?$`)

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

// NormalizeReleaseVersion trims a typed version and checks its length.
func NormalizeReleaseVersion(version string) (string, error) {
	version = strings.TrimSpace(version)
	if version == "" || utf8.RuneCountInString(version) > MaxReleaseVersionLength {
		return "", ErrInvalidReleaseVersion
	}
	return version, nil
}
