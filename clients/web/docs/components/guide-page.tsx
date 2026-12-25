import type { Metadata } from 'next';
import { notFound } from 'next/navigation';
import { getGuidePage, getGuidePages, guidePageHtml, guidePagePath } from '../lib/guide';
import { DOC_LANGUAGES, type DocLanguage } from '../lib/languages';
import { moduleName, strings } from '../lib/strings';
import { ArticlePage } from './article-page';

export type GuideRouteProps = {
  params: Promise<{ slug: string[] }>;
};

export const guideStaticParams = () => getGuidePages().map(({ id }) => ({ slug: id.split('.') }));

export async function guideMetadata(
  language: DocLanguage,
  { params }: GuideRouteProps
): Promise<Metadata> {
  const page = getGuidePage((await params).slug);
  if (!page) return {};
  const { title, summary } = page.text[language];
  return {
    title,
    description: summary,
    alternates: {
      canonical: guidePagePath(language, page.id),
      languages: Object.fromEntries(
        DOC_LANGUAGES.map((target) => [target, guidePagePath(target, page.id)])
      ),
    },
  };
}

export async function GuidePage({ language, params }: GuideRouteProps & { language: DocLanguage }) {
  const page = getGuidePage((await params).slug);
  if (!page) notFound();

  return (
    <ArticlePage
      language={language}
      route={guidePagePath(language, page.id)}
      category={strings(language).guideGroup(moduleName(language, page.module))}
      title={page.text[language].title}
      html={guidePageHtml(page, language)}
      contents={page.sections.map(({ anchor, text }) => ({
        title: text[language].title,
        id: anchor,
        level: 2,
      }))}
    />
  );
}
