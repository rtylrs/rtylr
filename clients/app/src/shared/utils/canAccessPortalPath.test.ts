import { describe, expect, it } from 'vitest';
import { createEffectiveAccess } from '../../../test/effectiveAccess';
import { canAccessPortalPath } from './canAccessPortalPath';

describe('Portal migrated app deep links', () => {
  it('allows legacy CRM home redirects for a campaigns-only member without widening customer access', () => {
    const user = {
      effectiveAccess: createEffectiveAccess('crm', { permissions: ['crm:campaigns:view'] }),
    };
    expect(canAccessPortalPath(user, '/crm/')).toBe(true);
    expect(canAccessPortalPath(user, '/crm/campaigns/')).toBe(true);
    expect(canAccessPortalPath(user, '/crm/customers/')).toBe(false);
  });
  it('allows legacy ERP home and settings redirects while preserving the member permission boundary', () => {
    const user = {
      effectiveAccess: createEffectiveAccess('erp', {
        permissions: ['erp:products:view', 'erp:settings:view'],
      }),
    };
    expect(canAccessPortalPath(user, '/erp/')).toBe(true);
    expect(canAccessPortalPath(user, '/settings/erp/')).toBe(true);
    expect(canAccessPortalPath(user, '/erp/inventory/')).toBe(false);
    expect(canAccessPortalPath(user, '/settings/crm/')).toBe(false);
  });
});

describe('remaining app member routes', () => {
  it('keeps Finance invoices readable without granting creation, expenses or settings', () => {
    const user = {
      effectiveAccess: createEffectiveAccess('finance', { permissions: ['finance:invoices:view'] }),
    };
    expect(canAccessPortalPath(user, '/finance/invoices')).toBe(true);
    expect(canAccessPortalPath(user, '/finance/invoices/123')).toBe(true);
    expect(canAccessPortalPath(user, '/finance/invoices/new')).toBe(false);
    expect(canAccessPortalPath(user, '/finance/expenses')).toBe(false);
    expect(canAccessPortalPath(user, '/settings/finance')).toBe(false);
  });

  it('opens Finance settings to members granted to manage them', () => {
    const manager = {
      effectiveAccess: createEffectiveAccess('finance', {
        permissions: ['finance:settings:manage'],
      }),
    };
    expect(canAccessPortalPath(manager, '/settings/finance')).toBe(true);
    expect(canAccessPortalPath(manager, '/finance/settings')).toBe(true);
    expect(canAccessPortalPath(manager, '/finance/invoices')).toBe(false);
  });

  it('opens Reconcile with either reconciliation permission, as the server does', () => {
    const viewer = {
      effectiveAccess: createEffectiveAccess('finance', {
        permissions: ['finance:reconciliation:view'],
      }),
    };
    const manager = {
      effectiveAccess: createEffectiveAccess('finance', {
        permissions: ['finance:reconciliation:manage'],
      }),
    };
    const bankOnly = {
      effectiveAccess: createEffectiveAccess('finance', {
        permissions: ['finance:bank_feeds:view'],
      }),
    };
    expect(canAccessPortalPath(viewer, '/finance/reconcile')).toBe(true);
    expect(canAccessPortalPath(manager, '/finance/reconcile')).toBe(true);
    expect(canAccessPortalPath(bankOnly, '/finance/reconcile')).toBe(false);
  });
  it('keeps Recruit review separate from job management and branding', () => {
    const user = {
      effectiveAccess: createEffectiveAccess('recruit', {
        permissions: ['recruit:candidates:view'],
      }),
    };
    expect(canAccessPortalPath(user, '/recruit/submissions')).toBe(true);
    expect(canAccessPortalPath(user, '/recruit/careers')).toBe(false);
    expect(canAccessPortalPath(user, '/settings/recruit')).toBe(false);
  });
  it('keeps POS outside Portal even for licensed members and owners', () => {
    const user = {
      effectiveAccess: createEffectiveAccess('pos', { permissions: ['pos:orders:view'] }),
    };
    expect(canAccessPortalPath(user, '/pos/orders')).toBe(false);
    expect(
      canAccessPortalPath(
        { effectiveAccess: createEffectiveAccess('pos', { isOwner: true }) },
        '/pos/orders'
      )
    ).toBe(false);
    expect(canAccessPortalPath(user, '/settings/pos')).toBe(false);
    const unlicensed = { effectiveAccess: createEffectiveAccess('pos', { licensed: false }) };
    expect(canAccessPortalPath(unlicensed, '/pos')).toBe(false);
  });
  it('does not turn an HR app grant into general workspace settings access', () => {
    const user = {
      effectiveAccess: createEffectiveAccess('hr', { permissions: ['hr:employees:view'] }),
    };
    expect(canAccessPortalPath(user, '/hr/staff')).toBe(true);
    expect(canAccessPortalPath(user, '/hr/employees/new')).toBe(false);
    expect(canAccessPortalPath(user, '/settings/hr')).toBe(false);
    expect(canAccessPortalPath(user, '/hr/settings')).toBe(false);
  });

  it('allows an HR Admin holding hr:employees:manage into HR settings without workspace settings permission', () => {
    const hrAdmin = {
      effectiveAccess: createEffectiveAccess('hr', {
        permissions: ['hr:employees:view', 'hr:employees:manage', 'hr:time_off:approve'],
      }),
    };
    expect(canAccessPortalPath(hrAdmin, '/settings/hr')).toBe(true);
    expect(canAccessPortalPath(hrAdmin, '/hr/settings')).toBe(true);
    expect(canAccessPortalPath(hrAdmin, '/hr/setup')).toBe(true);
    expect(canAccessPortalPath(hrAdmin, '/settings/hr/leave-policy')).toBe(true);
    expect(canAccessPortalPath(hrAdmin, '/settings/general')).toBe(false);
  });
});

describe('HR employee self-service', () => {
  // The built-in Employee profile, which the server also gives anyone handed
  // the HR app without a profile.
  const employee = {
    effectiveAccess: createEffectiveAccess('hr', {
      permissions: ['hr:employees:view', 'hr:time_off:request'],
    }),
  };
  const selfService = [
    '/hr',
    '/hr/attendance',
    '/hr/leave',
    '/hr/leave/new',
    '/hr/time-off',
    '/hr/time-off/new',
    '/hr/my-schedule',
    '/hr/payroll/my-payslips',
    '/hr/payroll/my-payslips/view',
    '/hr/performance/my-review',
  ];
  const administration = [
    '/hr/setup',
    '/hr/settings',
    '/settings/hr',
    '/settings/hr/payroll-config',
    '/settings/hr/leave-policy',
    '/hr/employees/new',
    '/hr/staff/7/edit',
    '/hr/staff/reporting-lines',
    '/hr/payroll',
    '/hr/payroll/12',
    '/hr/timesheets',
    '/hr/timesheets/approvals',
    '/hr/onboarding',
    '/hr/one-on-ones',
    '/hr/operations',
  ];

  it('keeps staff pages out of leave-only profiles without hiding them from employee viewers', () => {
    const member = {
      effectiveAccess: createEffectiveAccess('hr', { permissions: ['hr:time_off:request'] }),
    };
    expect(canAccessPortalPath(member, '/hr/leave')).toBe(true);
    for (const path of [
      '/hr/staff',
      '/hr/reports',
      '/hr/org-chart',
      '/hr/documents',
      '/hr/benefits',
    ]) {
      expect(canAccessPortalPath(member, path), path).toBe(false);
      expect(canAccessPortalPath(employee, path), path).toBe(true);
    }
    expect(canAccessPortalPath(member, '/hr/one-on-ones')).toBe(false);
    expect(canAccessPortalPath(employee, '/hr/one-on-ones')).toBe(false);
  });

  it('opens every self-service screen to a plain employee', () => {
    for (const path of selfService) expect(canAccessPortalPath(employee, path), path).toBe(true);
  });

  it('keeps HR administration closed to a plain employee', () => {
    for (const path of administration)
      expect(canAccessPortalPath(employee, path), path).toBe(false);
  });

  it('opens everything to the owner and an admin, and administration to an HR manager', () => {
    const owner = { effectiveAccess: createEffectiveAccess('hr', { isOwner: true }) };
    const admin = { effectiveAccess: createEffectiveAccess('hr', { isAdmin: true }) };
    const manager = {
      effectiveAccess: createEffectiveAccess('hr', {
        permissions: [
          'hr:employees:view',
          'hr:employees:manage',
          'hr:time_off:request',
          'hr:time_off:approve',
          'hr:schedules:manage',
        ],
      }),
    };
    for (const path of [...selfService, ...administration]) {
      expect(canAccessPortalPath(owner, path), path).toBe(true);
      expect(canAccessPortalPath(admin, path), path).toBe(true);
    }
    for (const path of [
      ...selfService,
      '/hr/timesheets',
      '/hr/onboarding',
      '/hr/one-on-ones',
      '/hr/settings',
    ])
      expect(canAccessPortalPath(manager, path), path).toBe(true);
    expect(canAccessPortalPath(manager, '/hr/payroll')).toBe(false);
  });

  it('opens no HR screen to a member without HR or with HR but no profile', () => {
    const sales = {
      effectiveAccess: createEffectiveAccess('crm', { permissions: ['crm:customers:view'] }),
    };
    const noProfile = { effectiveAccess: createEffectiveAccess('hr', { hasAccess: false }) };
    for (const path of selfService) {
      expect(canAccessPortalPath(sales, path), path).toBe(false);
      expect(canAccessPortalPath(noProfile, path), path).toBe(false);
    }
  });
});

describe('standalone Automations access', () => {
  it('allows automation managers at both canonical routes without granting other CRM features', () => {
    const user = {
      effectiveAccess: createEffectiveAccess('crm', { permissions: ['crm:automations:manage'] }),
    };
    expect(canAccessPortalPath(user, '/automations')).toBe(true);
    expect(canAccessPortalPath(user, '/automations/new')).toBe(true);
    expect(canAccessPortalPath(user, '/crm/automations/new')).toBe(true);
    expect(canAccessPortalPath(user, '/crm/customers')).toBe(false);
  });
  it('does not widen access for other app members or unlicensed members', () => {
    expect(
      canAccessPortalPath(
        { effectiveAccess: createEffectiveAccess('flow', { permissions: ['flow:tasks:view'] }) },
        '/automations'
      )
    ).toBe(false);
    expect(
      canAccessPortalPath(
        { effectiveAccess: createEffectiveAccess('crm', { permissions: ['crm:customers:view'] }) },
        '/automations/new'
      )
    ).toBe(false);
    expect(
      canAccessPortalPath(
        {
          effectiveAccess: createEffectiveAccess('crm', {
            permissions: ['crm:automations:manage'],
            licensed: false,
          }),
        },
        '/automations'
      )
    ).toBe(false);
  });
});

describe('pager staff board', () => {
  it('opens for any member of the business, whatever apps they hold', () => {
    const user = {
      effectiveAccess: createEffectiveAccess('insights', { permissions: [] }),
    };
    expect(canAccessPortalPath(user, '/pager')).toBe(true);
    expect(canAccessPortalPath(user, '/pager/')).toBe(true);
    expect(canAccessPortalPath(null, '/pager')).toBe(false);
  });

  it('opens the counter poster and counter display to the same members', () => {
    const user = {
      effectiveAccess: createEffectiveAccess('insights', { permissions: [] }),
    };
    expect(canAccessPortalPath(user, '/pager/poster')).toBe(true);
    expect(canAccessPortalPath(null, '/pager/poster')).toBe(false);
    expect(canAccessPortalPath(user, '/pager/display')).toBe(true);
    expect(canAccessPortalPath(null, '/pager/display')).toBe(false);
    expect(canAccessPortalPath(user, '/pager/insights')).toBe(true);
    expect(canAccessPortalPath(null, '/pager/insights')).toBe(false);
  });
});

describe('Insights register route access', () => {
  it('requires insights:financial:view for /insights/register', () => {
    const financialViewer = {
      effectiveAccess: createEffectiveAccess('insights', {
        permissions: ['insights:financial:view'],
      }),
    };
    const dashboardOnly = {
      effectiveAccess: createEffectiveAccess('insights', {
        permissions: ['insights:dashboard:view'],
      }),
    };
    expect(canAccessPortalPath(financialViewer, '/insights/register')).toBe(true);
    expect(canAccessPortalPath(dashboardOnly, '/insights/register')).toBe(false);
  });
});

describe('Settings > Locations', () => {
  const posManager = (oneLocation = false) => {
    const effectiveAccess = createEffectiveAccess('pos', {
      permissions: ['pos:employees:manage', 'pos:orders:view'],
    });
    if (oneLocation) {
      effectiveAccess.apps[0]!.permissionScopes['pos:employees:manage'] = [
        { scopeType: 'pos_location', scopeId: '11' },
      ];
    }
    return { effectiveAccess };
  };

  it('lists Locations for a POS manager for the whole business, and no other workspace settings', () => {
    expect(canAccessPortalPath(posManager(), '/settings/locations')).toBe(true);
    expect(canAccessPortalPath(posManager(), '/settings/general')).toBe(false);
  });

  it('keeps Locations out of Settings for a POS manager of one location', () => {
    expect(canAccessPortalPath(posManager(true), '/settings/locations')).toBe(false);
  });

  it('still lists Locations for members who see the workspace settings', () => {
    const user = {
      effectiveAccess: createEffectiveAccess(undefined, {
        dashPermissions: ['hub:business:settings:view'],
      }),
    };
    expect(canAccessPortalPath(user, '/settings/locations')).toBe(true);
  });
});
