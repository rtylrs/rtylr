import {
  GuidePage,
  guideMetadata,
  guideStaticParams,
  type GuideRouteProps,
} from '../../../../components/guide-page';

export const dynamicParams = false;

export const generateStaticParams = guideStaticParams;

export const generateMetadata = (props: GuideRouteProps) => guideMetadata('ar', props);

export default function ArabicGuidePage({ params }: GuideRouteProps) {
  return <GuidePage language="ar" params={params} />;
}
