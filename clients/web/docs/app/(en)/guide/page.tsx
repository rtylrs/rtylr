import type { Metadata } from 'next';
import { GuideIndex } from '../../../components/guide-index';
import { strings } from '../../../lib/strings';

const { guideTitle, guideIntro } = strings('en');

export const metadata: Metadata = {
  title: guideTitle,
  description: guideIntro,
};

export default function GuideIndexPage() {
  return <GuideIndex language="en" />;
}
