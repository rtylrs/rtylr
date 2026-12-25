import Link from 'next/link';
import type { Doc } from '../lib/content';
import { getTableOfContents, renderMarkdown } from '../lib/markdown';
import { strings } from '../lib/strings';
import { DocsSidebar } from './docs-sidebar';

type DocsPageProps = {
  doc: Doc;
};

export function DocsPage({ doc }: DocsPageProps) {
  const text = strings('en');
  const toc = getTableOfContents(doc.body);

  return (
    <>
      <div className="docs-frame">
        <DocsSidebar language="en" currentRoute={doc.route} />

        <main className="doc-main">
          <nav className="breadcrumbs" aria-label={text.breadcrumbs}>
            <Link href="/">{text.breadcrumbHome}</Link><span>›</span><span>{doc.slug[0]?.replace(/-/g, ' ').toUpperCase() ?? 'DOCS'}</span><span>›</span><strong>{doc.title.toUpperCase()}</strong>
          </nav>
          <article className="prose" dangerouslySetInnerHTML={{ __html: renderMarkdown(doc.body) }} />
          <div className="need-help">
            <span>Need more help?</span>
            <Link href="/faq">Read the rtylr FAQ →</Link>
          </div>
        </main>

        <aside className="doc-toc" aria-label={text.onThisPage}>
          {toc.length > 0 && <p>{text.onThisPage}</p>}
          <ul>
            {toc.map((item) => (
              <li className={item.level === 3 ? 'toc-subitem' : ''} key={item.id}>
                <a href={`#${item.id}`}>{item.title}</a>
              </li>
            ))}
          </ul>
        </aside>
      </div>
    </>
  );
}
