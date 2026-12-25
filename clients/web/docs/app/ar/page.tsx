import type { Metadata } from 'next';
import { GuideIndex } from '../../components/guide-index';
import { guideIndexPath, languageAlternates } from '../../lib/languages';

export const metadata: Metadata = {
  alternates: languageAlternates('ar', guideIndexPath),
};

export default function ArabicHomePage() {
  return <GuideIndex language="ar" />;
}
