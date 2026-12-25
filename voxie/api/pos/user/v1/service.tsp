import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace pos.user.v1;

/** UserService defines POS roster operator endpoints. */
@route("/pos/user/v1")
interface UserService {
  /** Returns POS roster operators for a location. */
  @get
  @route("/users")
  listPOSUsers(...ListPOSUsersRequest): ListPOSUsersResponse;

  /** Creates a new POS roster operator. */
  @post
  @route("/users")
  createPOSUser(...CreatePOSUserRequest): CreatePOSUserResponse;

  /** Updates an existing POS roster operator. */
  @patch
  @route("/users/update")
  updatePOSUser(...UpdatePOSUserRequest): UpdatePOSUserResponse;

  /** Deactivates a POS roster operator. */
  @patch
  @route("/users/deactivate")
  deactivatePOSUser(...DeactivatePOSUserRequest): DeactivatePOSUserResponse;

  /** Verifies an operator PIN for terminal sign-in. */
  @post
  @route("/users/verify-pin")
  verifyPOSUserPIN(...VerifyPOSUserPINRequest): VerifyPOSUserPINResponse;

  /** Sets or resets an operator PIN. */
  @post
  @route("/users/set-pin")
  setPIN(...SetPINRequest): SetPINResponse;

  /** Clears an operator's PIN so they must choose a new one at next sign-in. */
  @post
  @route("/users/reset-pin")
  resetPIN(...ResetPINRequest): ResetPINResponse;

  /** Keeps a PIN sign-in when its till becomes another register of the same location. It returns the same sign-in, naming that register; it does not last longer. A register that is not at the sign-in's location is not found. */
  @post
  @route("/pin-register")
  pinRegister(...PinRegisterRequest): PinRegisterResponse;

  /** Records in the POS History that a PIN employee signed out. Sending it again records nothing new. */
  @post
  @route("/pin-sign-out")
  pinSignOut(...PinSignOutRequest): PinSignOutResponse;

  /** Lists the active staff at a location for a Register step (tips, advances): names only, under Use the Register. Send the PIN employee's token from verify-pin in the X-POS-Operator-Token header (OneKit contracts cannot declare headers yet, and a query parameter would put the token in URLs); without it the device account must hold Use the Register. */
  @get
  @route("/register-staff")
  listRegisterStaff(...ListRegisterStaffRequest): ListRegisterStaffResponse;
}
