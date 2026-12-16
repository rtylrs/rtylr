import {
  LayoutDashboard,
  DollarSign,
  Users,
  Package,
  Activity,
  Wallet,
  Banknote,
  FileText,
  FolderKanban,
} from 'lucide-react';
import { FLAG_KEYS } from '@voxire/config';
import type { PortalNavItem } from '../../shell/navigation';

export const insightsNavItems: PortalNavItem[] = [
  { key: 'overview', path: '/insights', icon: LayoutDashboard },
  { key: 'projects', path: '/insights/projects', icon: FolderKanban },
  { key: 'revenue', path: '/insights/revenue', icon: DollarSign },
  { key: 'customers', path: '/insights/customers', icon: Users },
  { key: 'products', path: '/insights/products', icon: Package },
  { key: 'operations', path: '/insights/operations', icon: Activity },
  { key: 'financial', path: '/insights/financial', icon: Wallet },
  { key: 'register', path: '/insights/register', icon: Banknote, flag: FLAG_KEYS.APP_POS_REGISTER },
  { key: 'reports', path: '/insights/reports', icon: FileText },
];
