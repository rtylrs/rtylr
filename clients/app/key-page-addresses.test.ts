import { readdirSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import { cleanAddresses } from '@voxire/observability';

const KEY = 'a1B2c3D4e5F6g7H8made_up';

// A page whose address is a key has to be known here before it ships.
describe('the pages of the apps', () => {
  const clients = dirname(dirname(fileURLToPath(import.meta.url)));
  const routeFiles = ['app/src', 'app/entrypoints', 'pos/src'].flatMap((folder) =>
    readdirSync(join(clients, folder), { recursive: true, encoding: 'utf8' })
      .filter((file) => /(^|[\\/])(router|routes|\w+Routes)\.tsx$/.test(file))
      .map((file) => join(clients, folder, file))
  );
  const keyPages = routeFiles.flatMap((file) =>
    [
      ...readFileSync(file, 'utf8').matchAll(
        /path: ['"]([^'"]*\$\w*(?:token|secret|code|key)\w*)['"]/gi
      ),
    ].map((match) => match[1])
  );

  it('finds them', () => {
    expect(keyPages).toEqual(
      expect.arrayContaining(['/invite/$token', '/verify/$token', '/t/$token'])
    );
  });

  it.each(keyPages)('hides the key of %s', (path) => {
    expect(cleanAddresses(path.replace(/\$\w+/g, KEY))).not.toContain(KEY);
  });
});
