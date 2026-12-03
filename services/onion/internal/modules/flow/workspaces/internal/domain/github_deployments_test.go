package domain

import "testing"

func TestParsePreviewComment(t *testing.T) {
	cases := []struct {
		name      string
		body      string
		wantEnvs  []string
		wantURLs  []string
		wantState string
	}{
		{
			name: "vercel table, ready",
			body: "[vc]: #abc\n**The latest updates on your projects**.\n\n| Name | Status | Preview | Updated |\n" +
				"| :--- | :----- | :------ | :------ |\n" +
				"| **web** | ✅ Ready ([Inspect](https://vercel.com/acme/web/AbC)) | [Visit Preview](https://web-git-fix-login-acme.vercel.app) | Nov 30, 2026 |",
			wantEnvs:  []string{"Vercel"},
			wantURLs:  []string{"https://web-git-fix-login-acme.vercel.app"},
			wantState: DeploymentReady,
		},
		{
			name:      "vercel building",
			body:      "| **web** | 🔄 Building ([Inspect](https://vercel.com/acme/web/x)) | [Visit Preview](https://web-abc-acme.vercel.app) |",
			wantEnvs:  []string{"Vercel"},
			wantURLs:  []string{"https://web-abc-acme.vercel.app"},
			wantState: DeploymentBuilding,
		},
		{
			name:      "netlify failed",
			body:      "### ❌ Deploy Preview for *acme* failed.\n|  Name | Link |\n| 🔨 Latest deploy log | https://app.netlify.com/sites/acme/deploys/1 |\n| 😎 Deploy Preview | https://deploy-preview-7--acme.netlify.app |",
			wantEnvs:  []string{"Netlify"},
			wantURLs:  []string{"https://deploy-preview-7--acme.netlify.app"},
			wantState: DeploymentFailed,
		},
		{
			name:      "cloudflare pages ready",
			body:      "## Deploying with Cloudflare Pages\n<table><tr><td>Status:</td><td>✅&nbsp; Deploy successful!</td></tr>\n<tr><td>Preview URL:</td><td><a href='https://1a2b.acme.pages.dev'>https://1a2b.acme.pages.dev</a></td></tr>",
			wantEnvs:  []string{"Cloudflare Pages"},
			wantURLs:  []string{"https://1a2b.acme.pages.dev"},
			wantState: DeploymentReady,
		},
		{
			name:      "netlify ready has a hammer row",
			body:      "### ✅ Deploy Preview for *acme* ready!\n| 🔨 Latest commit | abc |\n| 😎 Deploy Preview | https://deploy-preview-7--acme.netlify.app |",
			wantEnvs:  []string{"Netlify"},
			wantURLs:  []string{"https://deploy-preview-7--acme.netlify.app"},
			wantState: DeploymentReady,
		},
		{
			name:      "expo build page",
			body:      "Preview build ready: https://expo.dev/accounts/acme/projects/app/builds/42 (docs at https://expo.dev/docs)",
			wantEnvs:  []string{"Expo"},
			wantURLs:  []string{"https://expo.dev/accounts/acme/projects/app/builds/42"},
			wantState: DeploymentReady,
		},
		{
			name:      "other host only on a preview line",
			body:      "Coverage: https://codecov.io/gh/acme/web/pull/7\nPreview: https://pr-7.staging.acme.dev",
			wantEnvs:  []string{"pr-7.staging.acme.dev"},
			wantURLs:  []string{"https://pr-7.staging.acme.dev"},
			wantState: DeploymentReady,
		},
		{
			name: "no preview",
			body: "Coverage dropped 0.2%: https://codecov.io/gh/acme/web/pull/7 and https://github.com/acme/web/pull/7",
		},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			links, state := ParsePreviewComment(tc.body)
			if len(links) != len(tc.wantURLs) {
				t.Fatalf("links = %+v, want %v", links, tc.wantURLs)
			}
			for i, l := range links {
				if l.URL != tc.wantURLs[i] || l.Environment != tc.wantEnvs[i] {
					t.Fatalf("link %d = %+v, want %s %s", i, l, tc.wantEnvs[i], tc.wantURLs[i])
				}
			}
			if state != tc.wantState {
				t.Fatalf("state = %q, want %q", state, tc.wantState)
			}
		})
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
