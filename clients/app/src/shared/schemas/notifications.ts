import { z } from 'zod';

const appEnum = z.enum(['dash', 'pos', 'erp', 'hr', 'crm', 'finance', 'flow', 'recruit']);
const notifTypeEnum = z.enum(['info', 'success', 'warning', 'error']);
// int64 ids arrive as strings; "0" means none.
const optionalId = z
  .union([z.string(), z.number()])
  .optional()
  .transform((value) => (value === undefined || String(value) === '0' ? undefined : String(value)));

export const notificationSchema = z.object({
  id: z.union([z.string(), z.number()]).transform(String),
  title: z.string(),
  // `body` and `read` are omitempty: absent means empty and unread. One
  // notification without a body used to fail the whole page's parse.
  body: z.string().default(''),
  app: appEnum.catch('dash'),
  type: notifTypeEnum.catch('info'),
  read: z.boolean().default(false),
  createdAt: z.string(),
  // The Hub contract calls this field `link`; keep `href` as a compatibility
  // alias for older cached responses while the UI migrates to the contract.
  link: z.string().optional(),
  href: z.string().optional(),
  eventType: z.string().default(''),
  actorId: optionalId,
  actorName: z.string().default(''),
  subjectType: z.string().default(''),
  subjectId: optionalId,
  subjectTitle: z.string().default(''),
  contextLabel: z.string().default(''),
  contextColor: z.string().default(''),
  needsAction: z.boolean().default(false),
  done: z.boolean().default(false),
});

export type Notification = z.infer<typeof notificationSchema>;
