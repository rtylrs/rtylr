import { z } from 'zod';

/**
 * The search of /erp/receiving: the order to receive, when the order's own page opened it.
 * Anything but a positive id is dropped, and Receiving opens as usual.
 */
export const receivingSearch = z.object({
  order: z.coerce
    .string()
    .regex(/^[1-9]\d{0,18}$/)
    .optional()
    .catch(undefined),
});
