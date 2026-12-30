import { spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { afterAll, describe, expect, it } from 'vitest';

const WORKSPACE = dirname(fileURLToPath(import.meta.url));
const CLIENTS_ROOT = resolve(WORKSPACE, '..');
const SCRIPT = join(CLIENTS_ROOT, 'scripts/check-tenant-storage.mjs');

const fixtures: string[] = [];

afterAll(() => {
  for (const dir of fixtures) rmSync(dir, { recursive: true, force: true });
});

function runCheck(rootDir: string) {
  return spawnSync(process.execPath, [SCRIPT, '--root', rootDir], { encoding: 'utf8' });
}

function makeFixture(files: Record<string, string>) {
  const root = mkdtempSync(join(tmpdir(), 'tenant-storage-guard-'));
  fixtures.push(root);
  for (const [rel, content] of Object.entries(files)) {
    const full = join(root, rel);
    mkdirSync(dirname(full), { recursive: true });
    writeFileSync(full, content);
  }
  return root;
}

describe('check-tenant-storage.mjs', () => {
  // Scanning the whole workspace takes about 10 s on Windows, and over 80 s on a
  // laptop busy with builds.
  it('passes on the repository clients workspace', () => {
    const result = runCheck(CLIENTS_ROOT);
    expect(result.stderr).toBe('');
    expect(result.status).toBe(0);
    expect(result.stdout).toContain('0 violations');
  }, 300_000);

  it('fails when a new unkeyed Zustand persist() store is added', () => {
    const root = makeFixture({
      'app/src/shared/stores/draftStore.ts': `
        import { create } from 'zustand';
        import { persist } from 'zustand/middleware';
        export const useDraftStore = create()(persist(() => ({ draft: '' }), { name: 'draft-store' }));
      `,
    });
    const result = runCheck(root);
    expect(result.status).toBe(1);
    expect(result.stderr).toContain('unkeyed-persist');
    expect(result.stderr).toContain('app/src/shared/stores/draftStore.ts');
  });

  it('fails when a new direct localStorage write is added without tenantStorage', () => {
    const root = makeFixture({
      'pos/src/features/checkout/noteCache.ts': `
        export function saveNote(v: string) {
          localStorage.setItem('pos-order-note', v);
        }
      `,
    });
    const result = runCheck(root);
    expect(result.status).toBe(1);
    expect(result.stderr).toContain('direct-web-storage');
    expect(result.stderr).toContain('pos/src/features/checkout/noteCache.ts');
  });

  it('accepts stores and helpers using createTenantStateStorage / writeTenantItem', () => {
    const root = makeFixture({
      'app/src/shared/stores/safeStore.ts': `
        import { create } from 'zustand';
        import { createJSONStorage, persist } from 'zustand/middleware';
        import { createTenantStateStorage } from '@voxire/api';
        export const useSafeStore = create()(
          persist(() => ({ ok: true }), {
            name: 'safe-store',
            storage: createJSONStorage(() => createTenantStateStorage()),
          })
        );
      `,
      'pos/src/features/checkout/safeNote.ts': `
        import { writeTenantItem } from '@voxire/api';
        export function saveNote(v: string) {
          writeTenantItem('pos-order-note', v);
        }
      `,
    });
    const result = runCheck(root);
    expect(result.status).toBe(0);
    expect(result.stderr).toBe('');
  });
});
