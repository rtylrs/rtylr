import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace pos.user.v1;

/** POSUser is a POS roster operator. */
model POSUser {
  @encode(string)
  id: int64;

  @encode(string)
  business_id: int64;

  @encode(string)
  location_id: int64;

  name: string;

  /** role is the role value for this contract. */
  role: string;

  is_active: boolean;
  max_discount_pct: float64;
  can_void: boolean;
  can_refund: boolean;
  can_open_drawer: boolean;
  can_apply_discount: boolean;

  /** role_management identifies the authoritative Dash control-plane surface. */
  role_management?: RoleManagementManagedInDash;
}

/**
 * RoleManagementManagedInDash explains that POS role and capability changes
 * must be completed in Dash.
 */
model RoleManagementManagedInDash {
  @Onkt.required
  code: string;

  @Onkt.required
  dash_url: string;
}

model ListPOSUsersRequest {
  @query("location_id")
  @encode(string)
  location_id: int64;
}

model ListPOSUsersResponse {
  users: POSUser[];
}

model CreatePOSUserRequest {
  @Onkt.required
  @minValueExclusive(0)
  @encode(string)
  user_id?: int64;

  @Onkt.required
  @minValueExclusive(0)
  @encode(string)
  location_id?: int64;

  @Onkt.required
  name: string;

  /** pin is the pin value for this contract. */
  @Onkt.required
  pin: string;

  @minValue(0)
  hourly_rate: float64;
}

model CreatePOSUserResponse {
  @encode(string)
  id: int64;

  @Onkt.required
  role_management: RoleManagementManagedInDash;
}

model UpdatePOSUserRequest {
  @Onkt.required
  @minValueExclusive(0)
  @encode(string)
  id?: int64;

  @Onkt.required
  name: string;

  /** Optional replacement PIN. Omit it to preserve the current PIN. */
  pin: string;

  is_active: boolean;

  @minValue(0)
  hourly_rate: float64;
}

model UpdatePOSUserResponse {
  success: boolean;

  @Onkt.required
  role_management: RoleManagementManagedInDash;
}

model DeactivatePOSUserRequest {
  @Onkt.required
  @minValueExclusive(0)
  @encode(string)
  id?: int64;
}

model DeactivatePOSUserResponse {
  success: boolean;
}

model VerifyPOSUserPINRequest {
  /** location_id is the POS location where the operator is signing in. */
  @Onkt.required
  @minValueExclusive(0)
  @encode(string)
  location_id?: int64;

  /** user_id is the hub user id of the roster operator. */
  @Onkt.required
  @minValueExclusive(0)
  @encode(string)
  user_id?: int64;

  /** pin is the operator PIN. Sensitive: do not log this field. */
  @Onkt.required
  pin: string;

  /** terminal_id is the register the till runs as. It must be one of this business at location_id; the History names it. */
  @minValueExclusive(0)
  @encode(string)
  terminal_id?: int64;
}

model VerifyPOSUserPINResponse {
  /** user_id is the hub user id for the verified operator. */
  @encode(string)
  user_id: int64;

  /** pos_user_id is the POS roster row id. */
  @encode(string)
  pos_user_id: int64;

  /** location_id is the location where the operator signed in. */
  @encode(string)
  location_id: int64;

  /** role is the operator role at this location. */
  role: string;

  /** display_name is the operator name shown on receipts and session UI. */
  display_name: string;

  /** can_void grants void permission for this session. */
  can_void: boolean;

  /** can_refund grants refund permission for this session. */
  can_refund: boolean;

  /** can_open_drawer grants cash drawer access for this session. */
  can_open_drawer: boolean;

  /** can_apply_discount grants discount permission for this session. */
  can_apply_discount: boolean;

  max_discount_pct: float64;

  /** authorization_version changes whenever Dash authorization changes. */
  @encode(string)
  authorization_version: int64;

  @Onkt.required
  role_management: RoleManagementManagedInDash;

  /** operator_token proves to the server which employee signed in with their PIN at this location on this device. The POS sends it with every Register entry the employee records. Sensitive: do not log this field. */
  operator_token?: string;

  /** operator_token_expires_at is when operator_token stops being accepted for new entries (RFC 3339). The POS asks for the PIN again after it. */
  operator_token_expires_at?: string;
}

model SetPINRequest {
  @Onkt.required
  @minValueExclusive(0)
  @encode(string)
  user_id?: int64;

  @Onkt.required
  @minValueExclusive(0)
  @encode(string)
  location_id?: int64;

  @Onkt.required
  name: string;

  /** pin is the pin value for this contract. Sensitive: do not log this field. */
  @Onkt.required
  pin: string;
}

model SetPINResponse {
  success: boolean;
}

model ResetPINRequest {
  @Onkt.required
  @minValueExclusive(0)
  @encode(string)
  user_id?: int64;

  @Onkt.required
  @minValueExclusive(0)
  @encode(string)
  location_id?: int64;

  /** terminal_id is the register the till runs as. It must be one of this business at location_id; the History names it. */
  @minValueExclusive(0)
  @encode(string)
  terminal_id?: int64;
}

model ResetPINResponse {
  success: boolean;
}

model PinRegisterRequest {
  /** operator_token is the token verify-pin returned, before it ends. Sensitive: do not log this field. */
  @Onkt.required
  @maxLength(4096)
  operator_token: string;

  /** terminal_id is the register the till is now, at the location of the sign-in. */
  @Onkt.required
  @encode(string)
  terminal_id: int64;
}

model PinRegisterResponse {
  /** operator_token replaces the one sent. Sensitive: do not log this field. */
  operator_token: string;
}

model PinSignOutRequest {
  /** operator_token is the token verify-pin returned: it says who signs out, where and on which register. An ended token is accepted for 7 more days, so a till that was offline can still send it. Sensitive: do not log this field. */
  @Onkt.required
  @maxLength(4096)
  operator_token: string;

  /** occurred_at is when the employee signed out on the device (RFC 3339); it defaults to now. */
  @maxLength(64)
  occurred_at?: string;
}

model PinSignOutResponse {
  success: boolean;
}

/** RegisterStaffMember is a person a Register step can pay: no rates, roles or permissions. */
model RegisterStaffMember {
  /** pos_user_id is the person's POS roster row at this location. */
  @encode(string)
  pos_user_id: int64;

  /** user_id is the person's account in the business. */
  @encode(string)
  user_id: int64;

  name: string;
}

model ListRegisterStaffRequest {
  /** location_id is the till's location; Use the Register is checked there. */
  @Onkt.required
  @minValueExclusive(0)
  @query("location_id")
  @encode(string)
  location_id: int64;

  /** page is the 1-based page number. */
  @query("page")
  page?: int32;

  /** page_size is the number of rows to return, at most 200. */
  @query("page_size")
  page_size?: int32;
}

model ListRegisterStaffResponse {
  staff: RegisterStaffMember[];
  has_more: boolean;
}
