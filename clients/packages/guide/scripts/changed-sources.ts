// Advice for a pull request: which guide topics describe a file it changed.
// Usage: changed <base-ref>. Always exits 0, this is not a gate.
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { readCatalogue } from '../node/build.ts';
import { topicsToRecheck } from '../src/catalogue/changed.ts';

const repoRoot = fileURLToPath(new URL('../../../..', import.meta.url));

const warn = (message: string): void => {
  process.stdout.write(`::warning::${message}\n`);
};

try {
  const baseRef = process.argv[2];
  if (!baseRef) throw new Error('no base ref given');
  const diff = execFileSync('git', ['diff', '--name-only', `${baseRef}...HEAD`], {
    cwd: repoRoot,
    encoding: 'utf8',
    stdio: 'pipe',
    maxBuffer: 64 * 1024 * 1024,
  });

  for (const { id, sources } of topicsToRecheck(readCatalogue().topics, diff.split('\n'))) {
    warn(`guide topic ${id} may need a second look, changed: ${sources.join(', ')}`);
  }
} catch (error) {
  const reason = error instanceof Error ? error.message : String(error);
  warn(`guide topic check skipped: ${reason.trim().replace(/\s*\n\s*/g, ' ')}`);
}
