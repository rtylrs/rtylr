import assert from 'node:assert/strict';
import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import { test } from 'node:test';
import { readMetadata } from './ui-metadata.mjs';

async function fixture(t, hints) {
  const dir = await mkdtemp('ui-fixture-');
  t.after(() => rm(dir, { recursive: true }));
  const entry = `${dir}/main.tsp`;
  await writeFile(entry, `
    import "@onkt/typespec";
    namespace sample.v1;
    model Product { id: string; display_name: string; status: string; private_notes: string; }
    model Page { rows: Product[]; total: int32; }
    interface Catalog {
      ${hints}
      listProducts(): Page;
      getProduct(): Product;
    }
  `);
  return readMetadata(entry);
}

test('reads operation hints and defaults without exposing arbitrary fields', async t => {
  const metadata = await fixture(t, `
    @Onkt.meta("ui.label", "catalog.products")
    @Onkt.meta("ui.titleField", "display_name")
    @Onkt.meta("ui.columns", "status, display_name")
  `);
  assert.deepEqual(metadata['sample.v1.Catalog.listProducts'], {
    label: 'catalog.products', titleField: 'displayName', columns: ['status', 'displayName'],
  });
  assert.deepEqual(metadata['sample.v1.Catalog.getProduct'], {
    label: 'Product', titleField: 'id', columns: ['id', 'status'],
  });
});

test('rejects columns absent from the record', async t => {
  await assert.rejects(fixture(t, '@Onkt.meta("ui.columns", "total")'), /unknown or non-scalar field total/);
});

test('resolves the real activity list contract', async () => {
  const metadata = await readMetadata('api/main.tsp');
  assert.deepEqual(metadata['hub.activity.v1.ActivityService.listActivity'], {
    label: 'Activity', titleField: 'id', columns: ['id'],
  });
});
