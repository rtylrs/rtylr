#!/usr/bin/env node
/**
 * Fails when a client persisted Zustand store or direct localStorage /
 * sessionStorage access is added without going through the business-keyed
 * `@voxire/api` tenantStorage helper.
 *
 * Only real device preferences (theme, language, printer/alarm, UI layout),
 * auth identity stores (scrubbed on sign-out), public unauthenticated screens,
 * and the tenantStorage / businessContext helpers themselves are allow-listed.
 *
 * Usage:
 *   node clients/scripts/check-tenant-storage.mjs [--root <clients-dir>]
 */
import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { dirname, join, relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const DEFAULT_ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const SCAN_DIRS = ['app/src', 'app/entrypoints', 'pos/src', 'packages'];

// Persisted Zustand stores explicitly allowed without tenantStorage keying.
const ALLOWED_UNKEYED_PERSIST_FILES = new Set([
  // Device appearance / theme preferences
  'app/src/shared/stores/themeStore.ts',
  'pos/src/shared/stores/themeStore.ts',
  'packages/utils/src/appearance/appearanceStore.ts',
  'packages/caret/src/stores/settingsStore.ts',
  // Auth session identity stores (explicitly scrubbed on sign-out & switch)
  'app/entrypoints/auth/src/shared/stores/userStore.ts',
  'app/src/shared/stores/userStore.ts',
  'packages/auth/src/store.ts',
  // Unauthenticated public menu cart (validates stored business slug/id on load)
  'app/src/modules/public-menu/shared/stores/cartStore.ts',
]);

// Files explicitly allowed to touch localStorage / sessionStorage directly
// (device preferences, language, theme, audio/alarm, public unauthenticated
// pages, legacy quarantine, or the storage/session helpers themselves).
const ALLOWED_DIRECT_STORAGE_FILES = new Set([
  // Canonical tenant-storage & session-broadcast primitives
  'packages/api/src/tenantStorage.ts',
  'packages/api/src/businessContext.ts',
  'packages/utils/src/hooks/useLocalStorage.ts',
  // Auth redirect & session helpers
  'app/entrypoints/auth/src/shared/lib/storage.ts',
  // Device theme, appearance, language, layout & sound/alarm preferences
  'app/src/shared/stores/themeStore.ts',
  'packages/ui/src/components/AppearanceProvider.tsx',
  'packages/ui/src/components/ErrorBoundary.tsx',
  'packages/utils/src/appearance/appearanceStore.ts',
  'app/src/shared/hooks/useSyncNotificationLanguage.ts',
  'app/src/shared/hooks/useOnboardingTour.ts',
  'app/src/shared/avatar/FirstLoginAvatarPrompt.tsx',
  'app/src/shared/alarm/keepAlive.ts',
  'app/src/shell/PortalShell.tsx',
  'app/src/shell/portalLayout.ts',
  'app/src/features/caret/CaretWorkspace.tsx',
  'app/src/features/caret/useBuddyColor.ts',
  'packages/caret/src/components/CaretPanel.tsx',
  'app/src/modules/pager/shared/lib/ringtones.ts',
  'app/src/modules/pager/shared/lib/scanSession.ts',
  'app/src/modules/pager/shared/lib/ticketAlarm.ts',
  // Unauthenticated public brand cache
  'app/src/modules/public-menu/shared/hooks/usePublicBrandBundle.ts',
  // Legacy unkeyed POS quarantine migration
  'pos/src/shared/storage/legacyQuarantine.ts',
  // Existing UI display/banner/per-project preferences (ratchet down only;
  // new business data must use tenantStorage)
  'app/src/modules/crm/shared/lib/storage.ts',
  'app/src/modules/erp/shared/components/TrialBanner.tsx',
  'app/src/modules/finance/features/expenses/expenseDisplay.ts',
  'app/src/modules/finance/shared/components/TrialBanner.tsx',
  'app/src/modules/flow/features/projects/ProjectList.tsx',
  'app/src/modules/flow/features/projects/boardViewSettings.ts',
  'app/src/modules/flow/features/tasks/components/TaskActivityTabs.tsx',
  'app/src/modules/flow/features/time/AddHours.tsx',
  'app/src/modules/flow/features/time/PlannedWorkload.tsx',
  'app/src/modules/flow/shared/components/EpicProgressBar.tsx',
  'app/src/modules/flow/shared/components/TrialBanner.tsx',
  'app/src/modules/flow/shared/filters/useShowCompleted.ts',
  'app/src/modules/flow/shared/filters/useTaskFilters.ts',
  'app/src/modules/flow/shared/lib/lifePreferences.ts',
  'app/src/modules/flow/shared/lib/userProjectStorage.ts',
]);

const TENANT_STORAGE_MARKER =
  /\b(createTenantStateStorage|posBusinessStorage|posLocationStorage|readTenantItem|writeTenantItem|removeTenantItem|tenantStorage)\b/;
const PERSIST_CALL = /\bpersist\s*\(/;
const DIRECT_WEB_STORAGE = /\b(?:localStorage|sessionStorage)\.(?:getItem|setItem|removeItem)\b/;

function walkFiles(dir, out = []) {
  if (!existsSync(dir)) return out;
  for (const entry of readdirSync(dir)) {
    if (
      entry === 'node_modules' ||
      entry === 'dist' ||
      entry === 'coverage' ||
      entry === 'contracts' ||
      entry === '__tests__'
    ) {
      continue;
    }
    const full = join(dir, entry);
    const st = statSync(full);
    if (st.isDirectory()) {
      walkFiles(full, out);
    } else if (
      (entry.endsWith('.ts') || entry.endsWith('.tsx')) &&
      !entry.includes('.test.') &&
      !entry.includes('.spec.') &&
      !entry.endsWith('.d.ts')
    ) {
      out.push(full);
    }
  }
  return out;
}

export function checkClientsRoot(rootDir) {
  const violations = [];
  let scanned = 0;

  for (const sub of SCAN_DIRS) {
    const files = walkFiles(join(rootDir, sub));
    for (const file of files) {
      scanned += 1;
      const rel = relative(rootDir, file).replace(/\\/g, '/');
      const text = readFileSync(file, 'utf8');

      if (PERSIST_CALL.test(text) && !TENANT_STORAGE_MARKER.test(text)) {
        if (!ALLOWED_UNKEYED_PERSIST_FILES.has(rel)) {
          violations.push({
            file: rel,
            rule: 'unkeyed-persist',
            message:
              'Zustand persist() store does not use createTenantStateStorage / posBusinessStorage / posLocationStorage',
          });
        }
      }

      if (DIRECT_WEB_STORAGE.test(text) && !ALLOWED_DIRECT_STORAGE_FILES.has(rel)) {
        violations.push({
          file: rel,
          rule: 'direct-web-storage',
          message:
            'Direct localStorage/sessionStorage access outside tenantStorage helper (use readTenantItem/writeTenantItem or allow-list if pure device preference)',
        });
      }
    }
  }

  return { scanned, violations };
}

function parseRootArg(argv) {
  const idx = argv.indexOf('--root');
  if (idx !== -1 && argv[idx + 1]) {
    return resolve(argv[idx + 1]);
  }
  return DEFAULT_ROOT;
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const rootDir = parseRootArg(process.argv.slice(2));
  const { scanned, violations } = checkClientsRoot(rootDir);
  console.log(`Tenant storage check: scanned ${scanned} files, ${violations.length} violations`);
  if (violations.length > 0) {
    for (const v of violations) {
      console.error(`  [${v.rule}] ${v.file}: ${v.message}`);
    }
    process.exit(1);
  }
  console.log('ok');
}
