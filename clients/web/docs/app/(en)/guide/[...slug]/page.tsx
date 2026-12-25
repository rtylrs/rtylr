import {
  GuidePage,
  guideMetadata,
  guideStaticParams,
  type GuideRouteProps,
} from '../../../../components/guide-page';

export const dynamicParams = false;

export const generateStaticParams = guideStaticParams;

export const generateMetadata = (props: GuideRouteProps) => guideMetadata('en', props);

export default function EnglishGuidePage({ params }: GuideRouteProps) {
  return <GuidePage language="en" params={params} />;
}
