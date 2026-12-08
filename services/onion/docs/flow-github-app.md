# Flow GitHub App: permissions and events

Flow's GitHub integration runs as one GitHub App per environment. The app's
settings live on GitHub (Settings > Developer settings > GitHub Apps), so a
change there is made by whoever administers the app, not by a deploy.

## Repository permissions

| Permission | Access | Used for |
| --- | --- | --- |
| Metadata | Read | Required by GitHub for every app |
| Pull requests | Read | Pull request titles, state and head commit (T-376), and the Issue comment event on pull requests, which hosting bots post previews in (T-377) |
| Checks | Read | Check runs on pull request commits (T-376) |
| Commit statuses | Read | Statuses posted by CI systems that do not use checks (T-376) |
| Contents | Read | Published releases, which mark merged work as released (T-378) |
| Deployments | Read | Preview and production deployments on pull request commits (T-377) |

## Webhook events

Subscribe the app to:

- Installation and Installation repositories (connect, uninstall, suspend, repository access)
- Pull request
- Check run
- Status
- Deployment and Deployment status
- Issue comment
- Release

GitHub only sends an event the app subscribes to and has the permission for.
After the permissions change, every organisation that installed the app is
asked to accept them; until it does, its deliveries do not include the new
events.

## What Flow does with them

`POST /flow/github/webhook` verifies `X-Hub-Signature-256` with
`GITHUB_APP_WEBHOOK_SECRET`, records the delivery id (a repeat is ignored) and
then:

- `pull_request` stores the PR's title, state (open, draft, closed, merged) and
  head commit in `flow_github_pull_requests`, and updates the state on task
  links to it.
- `check_run` and `status` store each check on a commit in `flow_github_checks`.
  A late "in progress" delivery never undoes a completed check, and a re-run
  (a new check run with the same name) replaces the earlier result.
- `deployment` and `deployment_status` store each deployment in
  `flow_github_deployments` with its environment, state (building, ready,
  failed, replaced), URL and log. A late "in progress" never undoes a finished
  deployment. An environment named production, prod or live, or one GitHub
  flags as production, is kept for release tracking and not shown as a
  preview.
- `issue_comment` on a pull request is read only from allowlisted hosting
  bots, each bound to its own domain: `vercel[bot]` (`*.vercel.app`),
  `netlify[bot]` (`*.netlify.app`), `cloudflare-workers-and-pages[bot]`
  (`*.pages.dev`) and `expo[bot]` (`expo.dev/.../builds/...`). People and
  other bots (including `github-actions[bot]`) are ignored. Links go through
  the same validation as pasted task links (http/https, a host, no user
  info, at most 2048 characters). Each link's state comes from its own line
  when that line names one, else from the comment, with URLs removed first.
  An edit applies only if it is newer than the stored one, and a deleted
  comment removes its previews.
- Deployment and preview rows untouched for 30 days are pruned.
- All of this only happens while the `app.flow.previews` flag is on for the
  business. With it off, the webhook stores nothing and task reads carry no
  previews.
- A production deployment that succeeds, and a published `release` (not a
  draft or pre-release), add a release to every project that picked the
  repository (`flow_releases`, `flow_release_tasks`), while the
  `app.flow.releases` flag is on for the business. It holds the project's
  unreleased tasks linked to a pull request that the deploy or tag really
  contains: merged before the deploy started (or the release was published),
  and with its merge commit an ancestor of the deployed commit or the tag,
  checked through GitHub's compare API (Contents: Read). A PR GitHub cannot
  confirm waits for the next deploy. A deploy or tag with nothing new adds
  nothing, a redelivery never appends to an existing release, and a release
  can be undone. A deploy is named after its ref when that is a version
  (v1.4), else its short commit.

A task's PR link (`flow_task_links`, kind `github_pr`, ref `owner/repo#123`)
joins to the stored pull request. Tasks show the worst state of their open
pull requests' checks: failing, running or passing. A pull request's
previews are its deployments on its head commit (not its branch, which for a
fork PR is often `main`) plus the bot links on it, newest per environment; the task panel's "Open preview" button opens
the newest ready one.

Pull requests linked before the app received their events show "Waiting for
GitHub" until the next push or check on them.
