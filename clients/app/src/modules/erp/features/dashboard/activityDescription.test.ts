import fs from 'node:fs';
import path from 'node:path';
import i18next from 'i18next';
import { beforeAll, describe, expect, it } from 'vitest';

import { initTestI18n } from '../../shared/testing/i18n';
import type { ActivityEntry } from '../../shared/hooks/useActivity';
import { ACTIVITY_ACTIONS, ACTIVITY_SUBJECTS, describeActivity } from './activityDescription';

const entry = (fields: Partial<ActivityEntry>): ActivityEntry =>
  ({ id: '1', entityType: '', action: '', description: '', ...fields }) as ActivityEntry;

describe('describeActivity', () => {
  beforeAll(async () => {
    await initTestI18n('en');
  });

  it('builds the line from the record type and action when none was stored', () => {
    expect(describeActivity(entry({ entityType: 'product', action: 'created' }), i18next.t)).toBe(
      'Product created'
    );
    expect(
      describeActivity(entry({ entityType: 'purchase_order', action: 'status_changed' }), i18next.t)
    ).toBe('Purchase order status changed');
  });

  it('keeps a description the writer stored', () => {
    expect(
      describeActivity(
        entry({ entityType: 'task', action: 'created', description: 'Task "Count tills" created' }),
        i18next.t
      )
    ).toBe('Task "Count tills" created');
  });

  it('names an unknown record or action plainly instead of showing its code', () => {
    expect(
      describeActivity(entry({ entityType: 'pos_manager_pin', action: 'rotated' }), i18next.t)
    ).toBe('Record changed');
  });
});

describe('activity strings', () => {
  // The keys are built from codes, so the key resolution guard cannot see them.
  for (const lang of ['en', 'ar', 'fr']) {
    it(`has every built key in ${lang}`, () => {
      const file = path.resolve(__dirname, `../../locales/${lang}/erp.json`);
      const dashboard = JSON.parse(fs.readFileSync(file, 'utf8')).dashboard;
      for (const subject of [...ACTIVITY_SUBJECTS, 'record']) {
        expect(typeof dashboard.activitySubjects[subject], `${lang} ${subject}`).toBe('string');
      }
      for (const action of [...ACTIVITY_ACTIONS, 'changed']) {
        expect(dashboard.activityActions[action], `${lang} ${action}`).toContain('{{subject}}');
      }
    });
  }
});
