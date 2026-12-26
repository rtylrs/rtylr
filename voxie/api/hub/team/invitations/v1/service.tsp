import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace hub.team.invitations.v1;

/** InvitationsService defines hub team invitation endpoints. */
@route("/hub/team/invitations/v1")
interface InvitationsService {
  /** Sends a team invitation. */
  @post
  @route("/invitations")
  inviteUser(...InviteUserRequest): InviteUserResponse;

  /** Sends team invitations to multiple emails at once. */
  @post
  @route("/invitations/bulk")
  bulkInvite(...BulkInviteRequest): BulkInviteResponse;

  /** Emails a new link to someone who has not accepted yet. Earlier links stop working. */
  @post
  @route("/invitations/{user_id}/resend")
  resendInvitation(...ResendInvitationRequest): ResendInvitationResponse;

  /** Validates an invitation token. */
  @post
  @route("/invitations/verify")
  verifyInvite(...VerifyInviteRequest): VerifyInviteResponse;

  /** Accepts a team invitation. */
  @post
  @route("/invitations/accept")
  acceptInvite(...AcceptInviteRequest): AcceptInviteResponse;
}
