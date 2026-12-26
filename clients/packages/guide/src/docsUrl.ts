// Follows the addresses of clients/web/docs; web/docs/lib/guide.test.ts holds the two together.
const DOCS_ORIGIN = 'https://docs.rtylr.com';
// English pages have no prefix, and stand in for languages the docs do not have.
const PREFIXED_LANGUAGES = ['fr', 'ar'];

/** The docs page of a topic, at the topic's section when it is not the page itself. */
export function guideDocsUrl(topic: string, language: string): string {
  const [module, page, section] = topic.split('.');
  const [code] = language.split('-');
  const prefix = PREFIXED_LANGUAGES.includes(code) ? `/${code}` : '';
  const hash = section ? `#${section}` : '';
  return `${DOCS_ORIGIN}${prefix}/guide/${module}/${page}/${hash}`;
}
