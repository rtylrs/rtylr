import type { Metadata } from 'next';
import { GuideIndex } from '../../components/guide-index';
import { guideIndexPath, languageAlternates } from '../../lib/languages';

export const metadata: Metadata = {
  alternates: languageAlternates('fr', guideIndexPath),
};

export default function FrenchHomePage() {
  return <GuideIndex language="fr" />;
}
