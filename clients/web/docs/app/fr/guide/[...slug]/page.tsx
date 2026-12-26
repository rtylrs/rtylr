import {
  GuidePage,
  guideMetadata,
  guideStaticParams,
  type GuideRouteProps,
} from '../../../../components/guide-page';

export const dynamicParams = false;

export const generateStaticParams = guideStaticParams;

export const generateMetadata = (props: GuideRouteProps) => guideMetadata('fr', props);

export default function FrenchGuidePage({ params }: GuideRouteProps) {
  return <GuidePage language="fr" params={params} />;
}
