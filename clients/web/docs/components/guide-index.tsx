import Link from 'next/link';
import { getGuideModules, guidePagePath } from '../lib/guide';
import type { DocLanguage } from '../lib/languages';
import { moduleName, strings } from '../lib/strings';
import { DocsSidebar } from './docs-sidebar';

export function GuideIndex({ language }: { language: DocLanguage }) {
  const text = strings(language);

  return (
    <div className="docs-frame">
      <DocsSidebar language={language} currentRoute="" />
      <main className="doc-main guide-index">
        <h1>{text.guideTitle}</h1>
        <p className="guide-index__intro">{text.guideIntro}</p>
        {getGuideModules().map(({ module, pages }) => (
          <section key={module}>
            <h2>{moduleName(language, module)}</h2>
            <ul>
              {pages.map((page) => (
                <li key={page.id}>
                  <Link href={guidePagePath(language, page.id)}>
                    <strong>{page.text[language].title}</strong>
                    <span>{page.text[language].summary}</span>
                  </Link>
                </li>
              ))}
            </ul>
          </section>
        ))}
      </main>
    </div>
  );
}
