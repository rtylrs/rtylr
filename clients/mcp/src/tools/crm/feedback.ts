import type { Tool } from '../types.js';
import { ok, apiErr, qs } from '../types.js';

export const listFeedback: Tool = {
  name: 'crm_list_feedback',
  description: 'List customer feedback and reviews.',
  readOnly: true,
  inputSchema: {
    type: 'object',
    properties: {
      type: { type: 'string', description: 'Filter by feedback type' },
      source: { type: 'string', description: 'Filter by source' },
      min_score: { type: 'string', description: 'Lowest score to include' },
      max_score: { type: 'string', description: 'Highest score to include' },
      page: { type: 'string', description: 'Page number, from 1' },
      page_size: { type: 'string', description: 'Results per page' },
    },
  },
  handler: async (input, api) => {
    try {
      const res = await api.get(`/crm/feedback/v1/feedback${qs(input, ['type', 'source', 'min_score', 'max_score', 'page', 'page_size'])}`);
      return ok(res.data);
    } catch (e) {
      return apiErr(e);
    }
  },
};
