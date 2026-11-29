import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace hub.notification.v1;

/** NotificationService defines hub notification endpoints. */
@route("/hub/notification/v1")
interface NotificationService {
  /** Returns notifications for the current user. */
  @get
  @route("/notifications")
  listNotifications(...ListNotificationsRequest): ListNotificationsResponse;

  /** Marks all notifications as read. */
  @patch
  @route("/notifications/read-all")
  markAllRead(...MarkAllReadRequest): MarkAllReadResponse;

  /** Marks a single notification as read. */
  @patch
  @route("/notifications/{id}/read")
  markNotificationRead(
    ...MarkNotificationReadRequest,
  ): MarkNotificationReadResponse;

  /** Marks a needs-action notification as done, which also marks it read. */
  @patch
  @route("/notifications/{id}/done")
  markNotificationDone(
    ...MarkNotificationDoneRequest,
  ): MarkNotificationDoneResponse;

  /** Puts a notification off until later, or brings it back now. */
  @patch
  @route("/notifications/{id}/snooze")
  snoozeNotification(
    ...SnoozeNotificationRequest,
  ): SnoozeNotificationResponse;

  /** Marks several notifications read, unread or done, or snoozes them. */
  @post
  @route("/notifications/bulk")
  bulkNotifications(
    ...BulkNotificationsRequest,
  ): BulkNotificationsResponse;

  /** Pauses the caller's email and push in this workspace, or resumes them. */
  @put
  @route("/pause")
  pauseNotifications(
    ...PauseNotificationsRequest,
  ): PauseNotificationsResponse;

  /** The caller's per-project (or other container) levels. */
  @get
  @route("/levels")
  listNotificationLevels(
    ...ListNotificationLevelsRequest,
  ): ListNotificationLevelsResponse;

  /** Sets the caller's level for one container; default clears it. */
  @put
  @route("/levels")
  setNotificationLevel(
    ...SetNotificationLevelRequest,
  ): SetNotificationLevelResponse;

  /** The words and phrases the caller wants to hear about. */
  @get
  @route("/keywords")
  getNotificationKeywords(
    ...GetNotificationKeywordsRequest,
  ): NotificationKeywordsResponse;

  @put
  @route("/keywords")
  setNotificationKeywords(
    ...SetNotificationKeywordsRequest,
  ): NotificationKeywordsResponse;

  /** People whose assignments and mentions reach the caller in quiet hours and a pause. */
  @get
  @route("/important-people")
  getImportantPeople(...GetImportantPeopleRequest): ImportantPeopleResponse;

  @put
  @route("/important-people")
  setImportantPeople(...SetImportantPeopleRequest): ImportantPeopleResponse;

  /** Stops notifications about the record one of the caller's notifications is about. */
  @post
  @route("/notifications/{id}/mute")
  muteNotification(...MuteNotificationRequest): MuteNotificationResponse;

  /** Lists what the caller muted or snoozed. */
  @get
  @route("/mutes")
  listMutes(...ListMutesRequest): ListMutesResponse;

  /** Hears about a muted record again. */
  @post
  @route("/mutes/remove")
  removeMute(...RemoveMuteRequest): RemoveMuteResponse;

  /** The caller's notification choices, the workspace defaults and delivery settings. */
  @get
  @route("/preferences")
  getPreferences(...GetPreferencesRequest): GetPreferencesResponse;

  /** Saves the caller's own choices and delivery settings. */
  @put
  @route("/preferences")
  updatePreferences(...UpdatePreferencesRequest): UpdatePreferencesResponse;

  /** Saves the business's starting choices. Owners and admins only. */
  @put
  @route("/preferences/workspace")
  updateWorkspaceDefaults(
    ...UpdateWorkspaceDefaultsRequest,
  ): UpdateWorkspaceDefaultsResponse;

  /** Drops the caller's own choices so the workspace defaults apply again. */
  @post
  @route("/preferences/reset")
  resetPreferences(...ResetPreferencesRequest): ResetPreferencesResponse;

  /** The language the caller's notification emails are written in. */
  @get
  @route("/profile")
  getNotificationProfile(
    ...GetNotificationProfileRequest,
  ): GetNotificationProfileResponse;

  /** Records the language the caller reads RTYLR in, for emails and pushes. */
  @put
  @route("/profile")
  updateNotificationProfile(
    ...UpdateNotificationProfileRequest,
  ): UpdateNotificationProfileResponse;

  /** Whether this server sends pushes, and the key browsers subscribe with. */
  @get
  @route("/push/config")
  getPushConfig(...GetPushConfigRequest): GetPushConfigResponse;

  /** Saves this browser so the caller gets pushes on it. */
  @post
  @route("/push/subscriptions")
  registerPushSubscription(
    ...RegisterPushSubscriptionRequest,
  ): RegisterPushSubscriptionResponse;

  /** Stops pushes to this browser, for example on sign-out. */
  @post
  @route("/push/subscriptions/remove")
  removePushSubscription(
    ...RemovePushSubscriptionRequest,
  ): RemovePushSubscriptionResponse;
}
