import type { Tool } from '../types.js';
import { ok, apiErr, qs } from '../types.js';

export const listWorkspaces: Tool = {
  name: 'flow_list_workspaces',
  description: 'List all Flow workspaces the authenticated user has access to.',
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
      const res = await api.get(`/flow/workspace/v1/workspaces${qs(input, ['page', 'limit'])}`);
      return ok(res.data);
    } catch (e) {
      return apiErr(e);
    }
  },
};

export const createWorkspace: Tool = {
  name: 'flow_create_workspace',
  description: 'Create a new Flow workspace.',
  inputSchema: {
    type: 'object',
    properties: {
      name: { type: 'string', description: 'Workspace name' },
    },
    required: ['name'],
  },
  handler: async (input, api) => {
    try {
      const res = await api.post('/flow/workspaces', { name: input.name });
      return ok(res.data);
    } catch (e) {
      return apiErr(e);
    }
  },
};
