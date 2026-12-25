import { describe, expect, it } from 'vitest';
import type { CatalogueTopic } from './catalogue';
import { topicsToRecheck } from './changed';

const SCREEN = 'clients/app/src/account.tsx';
const SERVICE = 'services/onion/contexts/portal/src/account.rs';
const CONTENT = 'clients/packages/guide/content';

const text = { title: 'T', summary: 'S', body: 'B', more: '' };
const topic = (id: string, sources: string[]): CatalogueTopic => ({
  id,
  module: 'hub',
  sources,
  sections: [],
  text: { en: text, fr: text, ar: text },
});

const topics = [
  topic('hub.account', [SCREEN, SERVICE]),
  topic('hub.account.name', ['clients/app/src/name.tsx']),
];

describe('topicsToRecheck', () => {
  it('lists a topic when one of its sources changed', () => {
    expect(topicsToRecheck(topics, [SCREEN])).toEqual([{ id: 'hub.account', sources: [SCREEN] }]);
  });

  it('does not list a topic whose content changed in the same diff', () => {
    for (const language of ['en', 'fr', 'ar']) {
      for (const file of ['hub/account/index.md', 'hub/account.md']) {
        expect(topicsToRecheck(topics, [SCREEN, `${CONTENT}/${language}/${file}`])).toEqual([]);
      }
    }
    expect(topicsToRecheck(topics, [SCREEN, `${CONTENT}/en/hub/account/name.md`])).toEqual([
      { id: 'hub.account', sources: [SCREEN] },
    ]);
  });

  it('lists nothing when no source changed', () => {
    expect(topicsToRecheck(topics, ['clients/app/src/other.tsx', `${CONTENT}/README.md`])).toEqual(
      []
    );
  });

  it('lists a topic once when two of its sources changed, with both sources', () => {
    expect(topicsToRecheck(topics, [SERVICE, SCREEN])).toEqual([
      { id: 'hub.account', sources: [SCREEN, SERVICE] },
    ]);
  });
});
