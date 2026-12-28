import type { Tool } from '../types.js';
import { ok, apiErr, qs } from '../types.js';

export const listProjects: Tool = {
  name: 'flow_list_projects',
  description: 'List projects. Supports search and filtering by status.',
  readOnly: true,
  inputSchema: {
    type: 'object',
    properties: {
      q: { type: 'string', description: 'Search by name' },
      status: { type: 'string', description: 'Filter by status' },
      page: { type: 'string', description: 'Page number, from 1' },
      limit: { type: 'string', description: 'Results per page' },
    },
  },
  handler: async (input, api) => {
    try {
      const res = await api.get(`/flow/project/v2/projects${qs(input, ['q', 'status', 'page', 'limit'])}`);
      return ok(res.data);
    } catch (e) {
      return apiErr(e);
    }
  },
};

export const getProject: Tool = {
  name: 'flow_get_project',
  description: 'Get a single project by ID.',
  readOnly: true,
  inputSchema: {
    type: 'object',
    properties: {
      project_id: { type: 'string', description: 'Project ID' },
    },
    required: ['project_id'],
  },
  handler: async (input, api) => {
    try {
      const res = await api.get(`/flow/project/v2/projects/${encodeURIComponent(String(input.project_id))}`);
      return ok(res.data);
    } catch (e) {
      return apiErr(e);
    }
  },
};

export const createProject: Tool = {
  name: 'flow_create_project',
  description: 'Create a new project in a workspace.',
  inputSchema: {
    type: 'object',
    properties: {
      name: { type: 'string', description: 'Project name' },
      workspace_id: { type: 'string', description: 'Workspace ID' },
      description: { type: 'string' },
      color: { type: 'string', description: 'Hex color, e.g. #64C5B9' },
    },
    required: ['name', 'workspace_id'],
  },
  handler: async (input, api) => {
    try {
      const res = await api.post('/flow/projects', input);
      return ok(res.data);
    } catch (e) {
      return apiErr(e);
    }
  },
};

export const updateProject: Tool = {
  name: 'flow_update_project',
  description: 'Update a project name, description, or color.',
  inputSchema: {
    type: 'object',
    properties: {
      project_id: { type: 'string', description: 'Project ID' },
      name: { type: 'string' },
      description: { type: 'string' },
      color: { type: 'string' },
    },
    required: ['project_id'],
  },
  handler: async (input, api) => {
    try {
      const { project_id, ...body } = input;
      const res = await api.put(`/flow/projects/${encodeURIComponent(String(project_id))}`, body);
      return ok(res.data);
    } catch (e) {
      return apiErr(e);
    }
  },
};

export const deleteProject: Tool = {
  name: 'flow_delete_project',
  description: 'Delete a project and all its tasks permanently.',
  inputSchema: {
    type: 'object',
    properties: {
      project_id: { type: 'string', description: 'Project ID' },
    },
    required: ['project_id'],
  },
  handler: async (input, api) => {
    try {
      await api.delete(`/flow/projects/${encodeURIComponent(String(input.project_id))}`);
      return ok({ deleted: true, project_id: input.project_id });
    } catch (e) {
      return apiErr(e);
    }
  },
};
