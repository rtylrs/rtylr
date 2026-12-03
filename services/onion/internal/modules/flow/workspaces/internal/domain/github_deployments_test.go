package domain

import (
	"strings"
	"testing"
)

func TestParsePreviewComment(t *testing.T) {
	type want struct{ env, url, state string }
	cases := []struct {
		name  string
		login string
		body  string
		want  []want
	}{
		{
			name:  "vercel table, one state per project row",
			login: "vercel[bot]",
			body: "| Name | Status | Preview |\n| :--- | :----- | :------ |\n" +
				"| **web** | ✅ Ready ([Inspect](https://vercel.com/acme/web/AbC)) | [Visit Preview](https://web-git-fix-login-acme.vercel.app) |\n" +
				"| **docs** | 🔄 Building ([Inspect](https://vercel.com/acme/docs/x)) | [Visit Preview](https://docs-git-fix-login-acme.vercel.app) |",
			want: []want{
				{"Vercel", "https://web-git-fix-login-acme.vercel.app", DeploymentReady},
				{"Vercel", "https://docs-git-fix-login-acme.vercel.app", DeploymentBuilding},
			},
		},
		{
			name:  "a branch named error is not a failure",
			login: "vercel[bot]",
			body:  "| **web** | ✅ Ready | [Visit Preview](https://web-git-fix-error-toast-acme.vercel.app) |",
			want:  []want{{"Vercel", "https://web-git-fix-error-toast-acme.vercel.app", DeploymentReady}},
		},
		{
			name:  "netlify failed, the state on another line",
			login: "netlify[bot]",
			body:  "### ❌ Deploy Preview for *acme* failed.\n| 🔨 Latest deploy log | https://app.netlify.com/sites/acme/deploys/1 |\n| 😎 Deploy Preview | https://deploy-preview-7--acme.netlify.app |",
			want:  []want{{"Netlify", "https://deploy-preview-7--acme.netlify.app", DeploymentFailed}},
		},
		{
			name:  "netlify ready has a hammer row",
			login: "netlify[bot]",
			body:  "### ✅ Deploy Preview for *acme* ready!\n| 🔨 Latest commit | abc |\n| 😎 Deploy Preview | https://deploy-preview-7--acme.netlify.app |",
			want:  []want{{"Netlify", "https://deploy-preview-7--acme.netlify.app", DeploymentReady}},
		},
		{
			name:  "cloudflare's Deploying heading is not building",
			login: "cloudflare-workers-and-pages[bot]",
			body:  "## Deploying with Cloudflare Pages\n<tr><td>Status:</td><td>✅ Deploy successful!</td></tr>\n<tr><td>Preview URL:</td><td><a href='https://1a2b.acme.pages.dev'>https://1a2b.acme.pages.dev</a></td></tr>",
			want:  []want{{"Cloudflare Pages", "https://1a2b.acme.pages.dev", DeploymentReady}},
		},
		{
			name:  "expo build page, not its docs",
			login: "expo[bot]",
			body:  "Build ready: https://expo.dev/accounts/acme/projects/app/builds/42 (docs: https://expo.dev/docs)",
			want:  []want{{"Expo", "https://expo.dev/accounts/acme/projects/app/builds/42", DeploymentReady}},
		},
		{
			name:  "look-alike hosts",
			login: "expo[bot]",
			body:  "Preview https://notexpo.dev/x/builds/1 and https://expo.dev.evil.example/builds/2",
		},
		{
			name:  "punycode look-alike of vercel",
			login: "vercel[bot]",
			body:  "Preview https://xn--vercl-0ra.app/x",
		},
		{
			name:  "user info hides the real host",
			login: "vercel[bot]",
			body:  "Visit https://web-abc.vercel.app@evil.example/login",
		},
		{
			name:  "a bot links off its own domain",
			login: "vercel[bot]",
			body:  "Preview: https://deploy-preview-7--acme.netlify.app",
		},
		{
			name:  "a bot that is not a hosting bot",
			login: "github-actions[bot]",
			body:  "Preview: https://web-abc.vercel.app",
		},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			got := ParsePreviewComment(tc.login, tc.body)
			if len(got) != len(tc.want) {
				t.Fatalf("links = %+v, want %+v", got, tc.want)
			}
			for i, w := range tc.want {
				if got[i].Environment != w.env || got[i].URL != w.url || got[i].State != w.state {
					t.Fatalf("link %d = %+v, want %+v", i, got[i], w)
				}
			}
		})
	}
}

func TestWebURL(t *testing.T) {
	for raw, ok := range map[string]bool{
		"https://web-abc.vercel.app":                true,
		"http://localhost:3000/x":                   true,
		"javascript:alert(1)":                       false,
		"https://web.vercel.app@evil.example/login": false,
		"ftp://files.example":                       false,
		"https://" + strings.Repeat("a", 2050):      false,
	} {
		if _, got := WebURL(raw); got != ok {
			t.Errorf("WebURL(%.40q) ok = %v, want %v", raw, got, ok)
		}
	}
}

func TestGitHubDeploymentStateAndProduction(t *testing.T) {
	for in, want := range map[string]string{
		"queued": DeploymentBuilding, "in_progress": DeploymentBuilding, "success": DeploymentReady,
		"error": DeploymentFailed, "failure": DeploymentFailed, "inactive": DeploymentInactive, "weird": "",
	} {
		if got := GitHubDeploymentState(in); got != want {
			t.Errorf("GitHubDeploymentState(%q) = %q, want %q", in, got, want)
		}
	}
	if !IsProductionEnvironment("Production", false) || !IsProductionEnvironment("eu-main", true) {
		t.Error("production environment not detected")
	}
	if IsProductionEnvironment("Preview", false) {
		t.Error("Preview treated as production")
	}
}
