import type { Tool } from '../types.js';
import { ok, apiErr } from '../types.js';

export const kdsListOrders: Tool = {
  name: 'pos_kds_list_orders',
  description: 'List orders on the Kitchen Display System (KDS).',
  readOnly: true,
  inputSchema: { type: 'object', properties: {} },
  handler: async (_input, api) => {
    try {
      const res = await api.get('/pos/kds/v1/orders');
      return ok(res.data);
    } catch (e) {
      return apiErr(e);
    }
  },
};
