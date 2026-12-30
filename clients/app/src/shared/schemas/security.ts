import { z } from 'zod';

export const sessionSchema = z
  .object({
    id: z.union([z.string(), z.number()]).transform(String),
    ip: z.string().default(''),
    userAgent: z.string().default(''),
    createdAt: z.string().default(''),
    isCurrent: z.boolean().default(false),
  })
  .transform((s) => ({
    id: s.id,
    ip: s.ip,
    userAgent: s.userAgent,
    signedInAt: s.createdAt,
    current: s.isCurrent,
  }));

// Fields the backend doesn't return (2FA method, sso, password timestamp) are
// optional/defaulted so the page loads. Sessions come back as `activeSessions`;
// normalize to `sessions` which the page reads.
export const securityStateSchema = z
  .object({
    twoFactorEnabled: z.boolean().optional(),
    two_factor_enabled: z.boolean().optional(),
    mfaRequired: z.boolean().optional(),
    mfa_required: z.boolean().optional(),
    mfaEnrolled: z.boolean().optional(),
    mfaVerified: z.boolean().optional(),
    mfa_enrolled: z.boolean().optional(),
    organizationMfaEnforced: z.boolean().optional(),
    organization_mfa_enforced: z.boolean().optional(),
    canManageOrganizationMfa: z.boolean().optional(),
    can_manage_organization_mfa: z.boolean().optional(),
    recoveryAvailable: z.boolean().optional(),
    recovery_available: z.boolean().optional(),
    twoFactorMethod: z.enum(['app', 'sms']).nullable().default(null),
    sessions: z.array(sessionSchema).optional(),
    activeSessions: z.array(sessionSchema).optional(),
    active_sessions: z.array(sessionSchema).optional(),
    passwordChangedAt: z.string().optional(),
    ssoEnabled: z.boolean().default(false),
  })
  .transform((s) => ({
    twoFactorEnabled: s.twoFactorEnabled ?? s.two_factor_enabled ?? false,
    mfaRequired: s.mfaRequired ?? s.mfa_required ?? false,
    mfaEnrolled:
      s.mfaEnrolled ?? s.mfa_enrolled ?? s.twoFactorEnabled ?? s.two_factor_enabled ?? false,
    // Unknown, not false, when the server does not say.
    mfaVerified: s.mfaVerified,
    organizationMfaEnforced: s.organizationMfaEnforced ?? s.organization_mfa_enforced ?? false,
    canManageOrganizationMfa: s.canManageOrganizationMfa ?? s.can_manage_organization_mfa ?? false,
    recoveryAvailable: s.recoveryAvailable ?? s.recovery_available ?? false,
    twoFactorMethod: s.twoFactorMethod,
    sessions: s.sessions ?? s.activeSessions ?? s.active_sessions ?? [],
    passwordChangedAt: s.passwordChangedAt,
    ssoEnabled: s.ssoEnabled,
  }));

export type SecurityState = z.infer<typeof securityStateSchema>;
export type Session = z.infer<typeof sessionSchema>;
