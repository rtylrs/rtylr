import Link from 'next/link';
import type { Doc } from '../lib/content';
import { getTableOfContents, renderMarkdown } from '../lib/markdown';
import { ArticlePage } from './article-page';

type DocsPageProps = {
  doc: Doc;
};

export function DocsPage({ doc }: DocsPageProps) {
  return (
    <ArticlePage
      language="en"
      route={doc.route}
      category={doc.slug[0]?.replace(/-/g, ' ') ?? 'Docs'}
      title={doc.title}
      html={renderMarkdown(doc.body)}
      contents={getTableOfContents(doc.body)}
    >
      <div className="need-help">
        <span>Need more help?</span>
        <Link href="/faq">Read the rtylr FAQ →</Link>
      </div>
    </ArticlePage>
  );
}
