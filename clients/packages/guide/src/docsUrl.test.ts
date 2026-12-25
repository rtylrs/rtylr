import { describe, expect, it } from 'vitest';
import { guideDocsUrl } from './docsUrl';

describe('guideDocsUrl', () => {
  it('opens the page of a page topic', () => {
    expect(guideDocsUrl('hub.account', 'en')).toBe('https://docs.rtylr.com/guide/hub/account/');
  });

  it('opens the section of a topic on a page', () => {
    expect(guideDocsUrl('hub.account.phone', 'ar')).toBe(
      'https://docs.rtylr.com/ar/guide/hub/account/#phone'
    );
  });

  it.each([
    ['fr-CA', 'https://docs.rtylr.com/fr/guide/hub/account/'],
    ['de', 'https://docs.rtylr.com/guide/hub/account/'],
  ])('uses the docs language for "%s"', (language, url) => {
    expect(guideDocsUrl('hub.account', language)).toBe(url);
  });
});
