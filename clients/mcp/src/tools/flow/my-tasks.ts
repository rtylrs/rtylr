import type { Tool } from '../types.js';
import { ok, apiErr, qs } from '../types.js';

export const myTasks: Tool = {
  name: 'flow_my_tasks',
  description: 'List tasks assigned to the authenticated user.',
  readOnly: true,
  inputSchema: {
    type: 'object',
    properties: {
      page: { type: 'string', description: 'Page number, from 1' },
      limit: { type: 'string', description: 'Results per page' },
    },
  },
  handler: async (input, api) => {
    try {
      const res = await api.get(`/flow/task/v2/tasks/my${qs(input, ['page', 'limit'])}`);
      return ok(res.data);
    } catch (e) {
      return apiErr(e);
    }
  },
};
