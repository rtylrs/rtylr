import { useQuery } from '@tanstack/react-query';
import { projectV2, taskV2 } from './clients';
import { isNotOpenable } from './notOpenable';

export type LinkedItem = 'project' | 'task';

export interface OtherBusiness {
  id: number;
  name: string;
}

/**
 * The person's other business that holds a project or task they may open there,
 * or null. The server decides, and says no in one way for every reason, so
 * null never means "it exists, but not for you".
 */
export function useOtherBusiness(item: LinkedItem, id: string) {
  return useQuery<OtherBusiness | null>({
    queryKey: ['flow-other-business', item, id],
    queryFn: async () => {
      try {
        const found =
          item === 'project'
            ? await projectV2.getProjectBusiness({ id })
            : await taskV2.getTaskBusiness({ id });
        return { id: Number(found.businessId), name: found.businessName ?? '' };
      } catch (error) {
        if (isNotOpenable(error)) return null;
        throw error;
      }
    },
    enabled: id !== '',
    // Someone who was just given access should not wait to see the offer.
    staleTime: 0,
  });
}
