import Link from 'next/link';
import type { ReactNode } from 'react';
import { localPath, type DocLanguage } from '../lib/languages';
import type { Heading } from '../lib/markdown';
import { strings } from '../lib/strings';
import { DocsSidebar } from './docs-sidebar';

type ArticlePageProps = {
  language: DocLanguage;
  route: string;
  category: string;
  title: string;
  html: string;
  contents: Heading[];
  children?: ReactNode; // shown under the article
};

export function ArticlePage({
  language,
  route,
  category,
  title,
  html,
  contents,
  children,
}: ArticlePageProps) {
  const text = strings(language);

  return (
    <div className="docs-frame">
      <DocsSidebar language={language} currentRoute={route} />

      <main className="doc-main">
        <nav className="breadcrumbs" aria-label={text.breadcrumbs}>
          <Link href={localPath(language, '/')}>{text.breadcrumbHome}</Link>
          <span>›</span>
          <span>{category.toUpperCase()}</span>
          <span>›</span>
          <strong>{title.toUpperCase()}</strong>
        </nav>
        <article className="prose" dangerouslySetInnerHTML={{ __html: html }} />
        {children}
      </main>

      <aside className="doc-toc" aria-label={text.onThisPage}>
        {contents.length > 0 && <p>{text.onThisPage}</p>}
        <ul>
          {contents.map((item) => (
            <li className={item.level === 3 ? 'toc-subitem' : ''} key={item.id}>
              <a href={`#${item.id}`}>{item.title}</a>
            </li>
          ))}
        </ul>
      </aside>
    </div>
  );
}
