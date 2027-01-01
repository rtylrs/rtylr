import type { Tool } from '../types.js';
import { ok, apiErr, found } from '../types.js';

export const listSessions: Tool = {
  name: 'pos_list_sessions',
  description: 'List POS sessions.',
  readOnly: true,
  inputSchema: { type: 'object', properties: {} },
  handler: async (_input, api) => {
    try {
      const res = await api.get('/pos/session/v1/sessions');
      return ok(res.data);
    } catch (e) {
      return apiErr(e);
    }
  },
};

export const getSession: Tool = {
  name: 'pos_get_session',
  description: 'Get a POS session by ID.',
  readOnly: true,
  inputSchema: {
    type: 'object',
    properties: {
      session_id: { type: 'string', description: 'Session ID' },
    },
    required: ['session_id'],
  },
  handler: async (input, api) => {
    try {
      const res = await api.get('/pos/session/v1/sessions');
      return found(res.data?.sessions, input.session_id, 'Session');
    } catch (e) {
      return apiErr(e);
    }
  },
};

export const openSession: Tool = {
  name: 'pos_open_session',
  description: 'Open a new POS session.',
  inputSchema: {
    type: 'object',
    properties: {
      location_id: { type: 'string', description: 'Location ID' },
      opening_float: { type: 'string', description: 'Opening float amount in cents' },
    },
    required: ['location_id'],
  },
  handler: async (input, api) => {
    try {
      const res = await api.post('/pos/sessions', input);
      return ok(res.data);
    } catch (e) {
      return apiErr(e);
    }
  },
};

export const closeSession: Tool = {
  name: 'pos_close_session',
  description: 'Close a POS session.',
  inputSchema: {
    type: 'object',
    properties: {
      session_id: { type: 'string', description: 'Session ID' },
      closing_float: { type: 'string', description: 'Closing float amount in cents' },
    },
    required: ['session_id'],
  },
  handler: async (input, api) => {
    try {
      const { session_id, ...body } = input;
      const res = await api.post(`/pos/sessions/${encodeURIComponent(String(session_id))}/close`, body);
      return ok(res.data);
    } catch (e) {
      return apiErr(e);
    }
  },
};
