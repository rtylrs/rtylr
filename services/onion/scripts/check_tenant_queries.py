#!/usr/bin/env python3
"""Fail the build when a SQL query on a tenant table reads, updates or deletes
by id without a business_id predicate.

Pure static analysis: reads schema and query files and touches no database, so
it runs cleanly in CI and local pre-commit/Makefile checks.

Rules enforced:
  1. Across ALL modules: any named sqlc SELECT, UPDATE or DELETE targeting a
     table with a `business_id` column (excluding the global identity table
     `users`) whose WHERE clause filters by `id` must also predicate on
     `business_id`, unless explicitly listed in a tracked allowlist below.
  2. Across POS (`internal/modules/pos/**`): any sqlc query OR raw Go SQL
     statement (SELECT, UPDATE, DELETE) targeting a tenant table must predicate
     on `business_id` in its WHERE clause, even when filtering by a foreign key
     such as `session_id` or `location_id`.

Usage:
    python3 scripts/check_tenant_queries.py            # check and fail on violations
    python3 scripts/check_tenant_queries.py --report   # also list allowlisted entries
"""

import argparse
import glob
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

# Global identity table: `users.business_id` is only a user's default/home
# business pointer; a single user account belongs to multiple businesses via
# `authorization_business_members`.
NON_TENANT_TABLES = {"users"}

# Only non-tenant-context queries in POS (internal outbox relay and Paddle
# HMAC-signed webhook lookup by globally unique paddle_transaction_id).
POS_NON_TENANT_CONTEXT_ALLOWLIST = {
    ("internal/modules/pos/internal/outbox/sql/queries/events.sql", "PendingFacts"),
    ("internal/modules/pos/internal/outbox/sql/queries/events.sql", "MarkRelayed"),
    ("internal/modules/pos/orders/sql/queries/pos_orders.sql", "GetOrderIDByPaddleTransaction"),
    ("internal/modules/pos/orders/internal/infrastructure/repository_discount.go", "paddle_tx_lookup"),
}

# Internal background worker queue claims/acks, platform super-admin console,
# and single-tenant VoxHire platform admin panel.
WORKER_AND_PLATFORM_ALLOWLIST = {
    # Outbox relays (internal worker)
    ("internal/modules/booking/internal/outbox/sql/queries/events.sql", "MarkRelayed"),
    ("internal/modules/crm/internal/outbox/sql/queries/events.sql", "MarkRelayed"),
    ("internal/modules/erp/internal/outbox/sql/queries/events.sql", "MarkRelayed"),
    ("internal/modules/finance/internal/outbox/sql/queries/events.sql", "MarkRelayed"),
    ("internal/modules/flow/workspaces/internal/outbox/sql/queries/events.sql", "MarkRelayed"),
    ("internal/modules/organization/team/internal/outbox/sql/queries/events.sql", "MarkRelayed"),
    ("internal/modules/store/internal/outbox/sql/queries/events.sql", "MarkRelayed"),
    ("internal/modules/support/internal/outbox/sql/queries/events.sql", "MarkRelayed"),
    ("internal/platform/eventbus/sql/queries/event_dispatch.sql", "MarkEventDispatched"),
    # Background worker job queues
    ("internal/modules/automations/sql/queries/automation_runs.sql", "ClaimAutomationRun"),
    ("internal/modules/automations/sql/queries/automation_runs.sql", "MarkAutomationRunSucceeded"),
    ("internal/modules/automations/sql/queries/automation_runs.sql", "MarkAutomationRunFailed"),
    ("internal/modules/automations/sql/queries/automation_runs.sql", "MarkAutomationRunDead"),
    ("internal/modules/caret/buddy/sql/queries/routines.sql", "AdvanceRoutine"),
    ("internal/modules/caret/buddy/sql/queries/runs.sql", "MarkRunRunning"),
    ("internal/modules/caret/buddy/sql/queries/runs.sql", "FinishRun"),
    ("internal/modules/notifications/sql/queries/notifications.sql", "ClaimEmailRows"),
    ("internal/modules/notifications/sql/queries/notifications.sql", "ReleaseEmailRows"),
    ("internal/modules/notifications/sql/queries/notifications.sql", "DropEmailDue"),
    ("internal/modules/notifications/sql/queries/notifications.sql", "DeferEmailDue"),
    ("internal/modules/notifications/sql/queries/notifications.sql", "ClaimPushRows"),
    ("internal/modules/notifications/sql/queries/notifications.sql", "ReleasePushRows"),
    ("internal/modules/notifications/sql/queries/notifications.sql", "DropPushDue"),
    ("internal/modules/notifications/sql/queries/notifications.sql", "DeferPushDue"),
    ("internal/modules/webhooks/sql/queries/webhook_delivery.sql", "ClaimWebhookDelivery"),
    ("internal/modules/webhooks/sql/queries/webhook_delivery.sql", "MarkWebhookDelivered"),
    ("internal/modules/webhooks/sql/queries/webhook_delivery.sql", "MarkWebhookDeliveryFailed"),
    ("internal/modules/webhooks/sql/queries/webhook_delivery.sql", "MarkWebhookDeliveryDead"),
    # Platform super-admin console (cross-business by design)
    ("internal/modules/organization/console/sql/queries/addons.sql", "GetAddonGrantScope"),
    ("internal/modules/organization/console/sql/queries/grants.sql", "GetGrantBusinessID"),
    ("internal/modules/organization/console/sql/queries/subscriptions.sql", "GetSubscriptionByID"),
    ("internal/modules/organization/console/sql/queries/subscriptions.sql", "UpdateSubscription"),
    ("internal/modules/organization/console/sql/queries/subscriptions.sql", "DeleteSubscription"),
    # VoxHire internal recruiter admin panel (separate admin JWT, owner_id-scoped)
    ("internal/modules/recruit/voxhire/sql/queries/recruit.sql", "GetCareerOpeningByID"),
    ("internal/modules/recruit/voxhire/sql/queries/recruit.sql", "UpdateCareer"),
    ("internal/modules/recruit/voxhire/sql/queries/recruit.sql", "SetCareerActive"),
}

# Flow task writes guarded in SQL via EXISTS(flow_project_members / flow_projects /
# flow_workspaces) checks. Tracked here so no new unscoped writes can be added.
FLOW_MEMBERSHIP_GUARDED_WRITES_ALLOWLIST = {
    ("internal/modules/flow/workspaces/sql/queries/columns.sql", "ClearTasksSectionID"),
    ("internal/modules/flow/workspaces/sql/queries/columns.sql", "MoveTaskToColumn"),
    ("internal/modules/flow/workspaces/sql/queries/helpers.sql", "RecalcActualHours"),
    ("internal/modules/flow/workspaces/sql/queries/labels.sql", "SetTaskLabels"),
}

# Existing non-POS read-only lookups by id without a business_id predicate.
# Listed in TENANT-REPORT.md under "Other modules". Ratchet down only: adding
# any new unscoped read fails CI.
LEGACY_OTHER_MODULE_READS_ALLOWLIST = {
    ("internal/modules/caret/buddy/sql/queries/buddies.sql", "GetBuddy"),
    ("internal/modules/caret/buddy/sql/queries/routines.sql", "GetRoutineByID"),
    ("internal/modules/erp/internal/stock/sql/queries/stock_core.sql", "GetWarehouseBusinessID"),
    ("internal/modules/flow/workspaces/sql/queries/helpers.sql", "GetTimeLogTaskID"),
    ("internal/modules/flow/workspaces/sql/queries/helpers.sql", "GetAttachmentUploader"),
    ("internal/modules/flow/workspaces/sql/queries/helpers.sql", "GetAttachmentTaskID"),
    ("internal/modules/flow/workspaces/sql/queries/helpers.sql", "GetTaskBusinessID"),
    ("internal/modules/flow/workspaces/sql/queries/helpers.sql", "IsWorkspaceMember"),
    ("internal/modules/flow/workspaces/sql/queries/helpers.sql", "GetProjectWorkspace"),
    ("internal/modules/flow/workspaces/sql/queries/helpers.sql", "GetColumnProject"),
    ("internal/modules/flow/workspaces/sql/queries/members.sql", "GetProjectOwnerWorkspace"),
    ("internal/modules/flow/workspaces/sql/queries/members.sql", "GetWorkspaceOwner"),
    ("internal/modules/flow/workspaces/sql/queries/projects_v2.sql", "GetProjectProxyFacts"),
    ("internal/modules/flow/workspaces/sql/queries/workspaces.sql", "GetTaskByID"),
    ("internal/modules/organization/user/sql/queries/users.sql", "GetUserAccessState"),
    ("internal/modules/support/tickets/sql/queries/support_tickets.sql", "GetTicketBusiness"),
}

# Console user deletion erases a deleted account from every business it ever
# belonged to, including ones it has left, so these writes are scoped by
# user_id alone on purpose. Only the console's DeleteUser reaches them.
ACCOUNT_ERASURE_ALLOWLIST = {
    ("internal/modules/pos/memberlocations/sql/queries/user_erasure.sql", "DeleteMemberLocationsForErasedUser"),
    ("internal/modules/pos/users/sql/queries/user_erasure.sql", "DeactivatePOSUsersForErasedUser"),
}

ALL_ALLOWLISTED = (
    POS_NON_TENANT_CONTEXT_ALLOWLIST
    | WORKER_AND_PLATFORM_ALLOWLIST
    | FLOW_MEMBERSHIP_GUARDED_WRITES_ALLOWLIST
    | LEGACY_OTHER_MODULE_READS_ALLOWLIST
    | ACCOUNT_ERASURE_ALLOWLIST
)

NAMED_QUERY_RE = re.compile(
    r"--\s*name:\s*(\w+)\s*:([a-z]+)\s*\n([\s\S]*?)(?=;\s*(?:\n|$)|--\s*name:|$)"
)
ID_PREDICATE_RE = re.compile(r"(?:^|[\s(,])(?:[A-Za-z_]\w*\.)?id\s*(?:=|IN\b)", re.I)


def discover_tenant_tables(root):
    tables = set()
    for base in (os.path.join(root, "internal/modules"), os.path.join(root, "internal/platform")):
        for path in glob.glob(os.path.join(base, "**/sql/**/*.sql"), recursive=True):
            if "/queries/" in path:
                continue
            with open(path, encoding="utf-8", errors="ignore") as fh:
                text = fh.read()
            for m in re.finditer(
                r"CREATE\s+TABLE(?:\s+IF\s+NOT\s+EXISTS)?\s+`?([A-Za-z_]\w*)`?\s*\((.*?)\n\)",
                text,
                re.S | re.I,
            ):
                table = m.group(1).lower()
                if re.search(r"\bbusiness_id\b", m.group(2), re.I):
                    tables.add(table)
            for m in re.finditer(
                r"ALTER\s+TABLE\s+`?([A-Za-z_]\w*)`?\s+(.*?);", text, re.S | re.I
            ):
                if re.search(
                    r"ADD\s+(?:COLUMN\s+)?(?:IF\s+NOT\s+EXISTS\s+)?`?business_id`?",
                    m.group(2),
                    re.I,
                ):
                    tables.add(m.group(1).lower())
    return tables - NON_TENANT_TABLES


def strip_sql_comments(sql):
    cleaned = re.sub(r"--[^\n]*", " ", sql)
    cleaned = re.sub(r"/\*[\s\S]*?\*/", " ", cleaned)
    return cleaned.replace("`", "")


def extract_where_clause(clean_sql):
    wm = re.search(r"\bWHERE\b([\s\S]*)$", clean_sql, re.I)
    if not wm:
        return ""
    return re.sub(
        r"\b(?:GROUP\s+BY|ORDER\s+BY|HAVING|LIMIT|FOR\s+UPDATE)\b[\s\S]*$",
        "",
        wm.group(1),
        flags=re.I,
    )


def primary_target_table(clean_sql, op):
    if op == "UPDATE":
        m = re.search(r"\bUPDATE\s+(?:IGNORE\s+)?([A-Za-z_]\w*)", clean_sql, re.I)
    elif op == "DELETE":
        m = re.search(r"\bDELETE\s+(?:[A-Za-z_]\w*\s+)?FROM\s+([A-Za-z_]\w*)", clean_sql, re.I)
    else:
        m = re.search(r"\bFROM\s+([A-Za-z_]\w*)", clean_sql, re.I)
    return m.group(1).lower() if m else ""


def scan_named_queries(root, tenant_tables):
    findings = []
    for base in (os.path.join(root, "internal/modules"), os.path.join(root, "internal/platform")):
        for path in sorted(glob.glob(os.path.join(base, "**/sql/queries/**/*.sql"), recursive=True)):
            rel = os.path.relpath(path, root)
            is_pos = rel.startswith("internal/modules/pos/")
            with open(path, encoding="utf-8", errors="ignore") as fh:
                text = fh.read()
            for m in NAMED_QUERY_RE.finditer(text):
                qname, _kind, body = m.group(1), m.group(2), m.group(3)
                clean = strip_sql_comments(body)
                op_m = re.search(r"\b(SELECT|UPDATE|DELETE|INSERT)\b", clean, re.I)
                if not op_m:
                    continue
                op = op_m.group(1).upper()
                if op == "INSERT":
                    continue
                table = primary_target_table(clean, op)
                if table not in tenant_tables:
                    continue
                where = extract_where_clause(clean)
                if re.search(r"\bbusiness_id\b", where, re.I):
                    continue
                # POS requires business_id on EVERY tenant query (including session_id/location_id).
                # Other modules require business_id on every read/update/delete filtering by id.
                if is_pos or ID_PREDICATE_RE.search(where):
                    findings.append((rel, qname, op, table))
    return findings


def scan_pos_raw_go_sql(root, tenant_tables):
    findings = []
    pos_root = os.path.join(root, "internal/modules/pos")
    if not os.path.isdir(pos_root):
        return findings
    for path in sorted(glob.glob(os.path.join(pos_root, "**/*.go"), recursive=True)):
        if path.endswith("_test.go") or "/sqlc/" in path:
            continue
        rel = os.path.relpath(path, root)
        with open(path, encoding="utf-8", errors="ignore") as fh:
            text = fh.read()
        for m in re.finditer(r"`([\s\S]*?)`", text):
            raw = m.group(1)
            if not re.search(r"\b(SELECT|UPDATE|DELETE)\b", raw, re.I):
                continue
            if not re.search(r"\bWHERE\b", raw, re.I):
                continue
            clean = strip_sql_comments(raw)
            op_m = re.search(r"\b(SELECT|UPDATE|DELETE)\b", clean, re.I)
            if not op_m:
                continue
            op = op_m.group(1).upper()
            table = primary_target_table(clean, op)
            if table not in tenant_tables:
                continue
            where = extract_where_clause(clean)
            if re.search(r"\bbusiness_id\b", where, re.I):
                continue
            # Identify known Paddle HMAC lookup stably rather than by brittle line number.
            tag = (
                "paddle_tx_lookup"
                if "paddle_transaction_id" in clean and op == "SELECT"
                else f"line:{text[: m.start()].count(chr(10)) + 1}"
            )
            findings.append((rel, tag, op, table))
    return findings


def check_root(root, allowlist=None):
    if allowlist is None:
        allowlist = ALL_ALLOWLISTED
    tenant_tables = discover_tenant_tables(root)
    findings = scan_named_queries(root, tenant_tables) + scan_pos_raw_go_sql(root, tenant_tables)
    violations = [f for f in findings if (f[0], f[1]) not in allowlist]
    allowlisted_hits = [f for f in findings if (f[0], f[1]) in allowlist]
    return tenant_tables, violations, allowlisted_hits


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", default=ROOT, help="services/onion root directory")
    parser.add_argument("--report", action="store_true", help="print allowlisted findings too")
    args = parser.parse_args()

    tenant_tables, violations, allowlisted_hits = check_root(args.root)
    print(
        f"Tenant query check: {len(tenant_tables)} tenant tables scanned, "
        f"{len(violations)} violations, {len(allowlisted_hits)} allowlisted"
    )
    if args.report:
        print("\nAllowlisted findings:")
        for rel, qname, op, table in allowlisted_hits:
            print(f"  [{op}] {rel} :: {qname} ({table})")

    if violations:
        print("\nFAIL: unscoped tenant-table queries found (missing business_id predicate):")
        for rel, qname, op, table in violations:
            print(f"  [{op}] {rel} :: {qname} (table: {table})")
        return 1

    print("ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())
