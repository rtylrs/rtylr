import type React from 'react';

import { CRMDemo } from '../home/FeaturesSection/demos/CRMDemo';
import { ERPDemo } from '../home/FeaturesSection/demos/ERPDemo';
import { FinanceDemo } from '../home/FeaturesSection/demos/FinanceDemo';
import { FlowDemo } from '../home/FeaturesSection/demos/FlowDemo';
import { HomeDemo } from '../home/FeaturesSection/demos/HomeDemo';
import { HRDemo } from '../home/FeaturesSection/demos/HRDemo';
import { InsightsDemo } from '../home/FeaturesSection/demos/InsightsDemo';
import { POSDemo } from '../home/FeaturesSection/demos/POSDemo';
import type { SolutionId } from '../../lib/solutions';

/**
 * The animated mock shown beside each page's capability list. Decorative,
 * and hidden from assistive technology where it is rendered. A business-type
 * page borrows the demo of the area that business leans on most.
 */
export const SOLUTION_DEMOS: Record<SolutionId, React.ComponentType<{ isActive: boolean }>> = {
  pos: POSDemo,
  erp: ERPDemo,
  crm: CRMDemo,
  hr: HRDemo,
  finance: FinanceDemo,
  flow: FlowDemo,
  insights: InsightsDemo,
  caret: HomeDemo,
  restaurants: POSDemo,
  retail: ERPDemo,
  services: FlowDemo,
  gyms: HRDemo,
};
