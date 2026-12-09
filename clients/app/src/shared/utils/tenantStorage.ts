import { createJSONStorage } from 'zustand/middleware';
import { createTenantStateStorage, getTenantKey } from '@voxire/api';

export { getTenantKey };

export const tenantStorage = createJSONStorage(() => createTenantStateStorage());
