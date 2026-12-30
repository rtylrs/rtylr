import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace hub.notification.v1;

/** Notification is a single hub notification entry. */
model Notification {
  @encode(string)
  id: int64;

  title: string;
  body: string;

  /** info, warning, success, error */
  type: string;

  /** The app the notification came from, for example flow; hub for platform notices. */
  app: string;

  read: boolean;

  /** When the record was created. */
  created_at: string;

  link: string;

  /** What happened, for example flow.task.assigned; empty for older platform notices. */
  event_type: string;

  /** Who caused it; 0 for system notices. */
  @encode(string)
  actor_id: int64;

  /** The actor's display name in this business; empty when unknown. */
  actor_name: string;

  /** The kind of record it is about, for example task; empty when none. */
  subject_type: string;

  @encode(string)
  subject_id: int64;

  /** The record's name when the event happened, for example the task title. */
  subject_title: string;

  /** Where the record lives, for example the project name. */
  context_label: string;

  /** A hex colour for the context, for example the project colour. */
  context_color: string;

  /** It asks the reader to do something; shown under "Needs you" until done. */
  needs_action: boolean;

  /** The needs-action work was handled, by the reader or in the app. */
  done: boolean;
}

model ListNotificationsRequest {
  /** Maximum records to return. Defaults to 50 and is capped by the server. */
  @query("limit")
  limit: int32;

  /** Opaque continuation token from a previous response. */
  @query("cursor")
  cursor: string;

  /** Only this app's notifications, for example flow. Empty lists every app. */
  @query("app")
  app?: string;

  /** Only one kind of event: assigned, mentioned, commented, status_changed or due_soon. */
  @query("kind")
  kind?: string;

  /** Only unread notifications. */
  @query("unread")
  unread?: boolean;

  /** The Done history instead: requests handled in the last 30 days. */
  @query("done")
  done?: boolean;

  /** Only what still waits for the caller: it needs action and is not done. Not valid with done. */
  @query("needs_you")
  needs_you?: boolean;
}

model ListNotificationsResponse {
  notifications: Notification[];
  next_cursor: string;

  /** With needs_you: how many match across every page. Otherwise 0. */
  needs_you_count: int32;
}

model MarkAllReadRequest {}

model MarkAllReadResponse {
  message: string;
}

model MarkNotificationReadRequest {
  @minValueExclusive(0)
  @encode(string)
  id: int64;
}

model MarkNotificationReadResponse {
  message: string;
}

model MarkNotificationsReadRequest {
  @minItems(1)
  @Onkt.encode("string")
  ids: int64[];
}

model MarkNotificationsReadResponse {
  message: string;
}

model MarkNotificationDoneRequest {
  @minValueExclusive(0)
  @encode(string)
  id: int64;
}

model MarkNotificationDoneResponse {
  message: string;
}

/** PreferenceChoice is one event on one channel, switched on or off. */
model PreferenceChoice {
  /** The catalogue event, for example flow.task.assigned. */
  @Onkt.required
  event_type: string;

  /** in_app, email or push. */
  @Onkt.required
  channel: string;

  enabled: boolean;
}

/** EffectivePreference is a choice as it applies, with where it came from. */
model EffectivePreference {
  event_type: string;
  channel: string;
  enabled: boolean;

  /** user (their own choice), workspace (the business default) or default (built in). */
  source: string;

  /** What applies when the person makes no choice of their own. */
  workspace_enabled: boolean;
}

/** DeliverySettings say when email and push may reach someone. */
model DeliverySettings {
  /** instant or digest. */
  @Onkt.required
  email_mode: string;

  /** When the daily digest is sent, as HH:MM in the person's time zone. */
  @Onkt.required
  digest_time: string;

  /** An IANA time zone, for example Asia/Beirut. */
  @Onkt.required
  timezone: string;

  quiet_enabled: boolean;

  /** HH:MM. Quiet hours may run past midnight. */
  @Onkt.required
  quiet_start: string;

  /** HH:MM. */
  @Onkt.required
  quiet_end: string;

  /** Bit 0 is Sunday through bit 6 Saturday. */
  quiet_days: int32;

  /** RFC 3339; email and push are paused until then. Empty when not paused. Read-only. */
  paused_until?: string;
}

model GetPreferencesRequest {}

model GetPreferencesResponse {
  /** Every catalogue event on every channel, as it applies to the caller. */
  preferences: EffectivePreference[];

  /** The business's starting choices. */
  workspace: EffectivePreference[];

  delivery: DeliverySettings;

  /** The caller owns or administers the business and may change workspace defaults. */
  can_manage_workspace: boolean;
}

model UpdatePreferencesRequest {
  /** Only the choices that changed; at most 200. */
  preferences: PreferenceChoice[];

  /** Sent when the email rhythm or quiet hours changed. */
  delivery?: DeliverySettings;
}

model UpdatePreferencesResponse {
  message: string;
}

model UpdateWorkspaceDefaultsRequest {
  /** Only the choices that changed; at most 200. */
  preferences: PreferenceChoice[];
}

model UpdateWorkspaceDefaultsResponse {
  message: string;
}

model ResetPreferencesRequest {}

model ResetPreferencesResponse {
  message: string;
}

/** Mute is a record the caller no longer hears about. */
model Mute {
  app: string;
  subject_type: string;

  @encode(string)
  subject_id: int64;

  subject_title: string;
  context_label: string;
  created_at: string;
}

/** SnoozedNotification is a notification put off until later. */
model SnoozedNotification {
  @encode(string)
  id: int64;

  app: string;
  title: string;
  subject_title: string;
  context_label: string;

  /** When it comes back, RFC 3339. */
  until: string;
}

model ListMutesRequest {}

model ListMutesResponse {
  mutes: Mute[];
  snoozed: SnoozedNotification[];
}

model MuteNotificationRequest {
  /** One of the caller's notifications; its record is muted. */
  @minValueExclusive(0)
  @encode(string)
  id: int64;
}

model MuteNotificationResponse {
  message: string;
}

model RemoveMuteRequest {
  @Onkt.required
  app: string;

  @Onkt.required
  subject_type: string;

  @minValueExclusive(0)
  @encode(string)
  subject_id: int64;
}

model RemoveMuteResponse {
  message: string;
}

model SnoozeNotificationRequest {
  @minValueExclusive(0)
  @encode(string)
  id: int64;

  /** RFC 3339, within the next 30 days. Empty brings it back now. */
  until: string;
}

model SnoozeNotificationResponse {
  message: string;
}

model BulkNotificationsRequest {
  /** read, unread, done or snooze. Done marks requests handled and anything else read. */
  @Onkt.required
  action: string;

  @minItems(1)
  @maxItems(200)
  @Onkt.encode("string")
  ids: int64[];

  /** For snooze: RFC 3339, within the next 30 days. */
  until?: string;
}

model BulkNotificationsResponse {
  /** How many of the caller's notifications changed. */
  changed: int32;
}

model PauseNotificationsRequest {
  /** RFC 3339, within the next 30 days. Empty resumes email and push now. */
  until: string;
}

model PauseNotificationsResponse {
  /** RFC 3339; empty when not paused. */
  paused_until: string;
}

model NotificationLevel {
  /** The app the container belongs to, for example flow. */
  @Onkt.required
  app: string;

  /** The kind of container, for example project. */
  @Onkt.required
  scope_type: string;

  @encode(string)
  scope_id: int64;

  /** all, default, mentions or mute. */
  @Onkt.required
  level: string;
}

model ListNotificationLevelsRequest {}

model ListNotificationLevelsResponse {
  /** The caller's levels in this workspace; containers without one use the normal settings. */
  levels: NotificationLevel[];
}

model SetNotificationLevelRequest {
  ...NotificationLevel;
}

model SetNotificationLevelResponse {
  level: NotificationLevel;
}

model GetNotificationKeywordsRequest {}

model NotificationKeywordsResponse {
  keywords: string[];
}

model SetNotificationKeywordsRequest {
  /** Up to 20, each 2 to 60 characters. Replaces the whole list. */
  @maxItems(40)
  keywords: string[];
}

model GetImportantPeopleRequest {}

model ImportantPerson {
  @encode(string)
  user_id: int64;

  name: string;
}

model ImportantPeopleResponse {
  @Onkt.encode("string")
  user_ids: int64[];

  /** Everyone in this workspace the caller can choose from, by name. */
  people: ImportantPerson[];
}

model SetImportantPeopleRequest {
  /** Up to 20 people in this workspace. Replaces the whole list. */
  @maxItems(40)
  @Onkt.encode("string")
  user_ids: int64[];
}

model GetNotificationProfileRequest {}

model GetNotificationProfileResponse {
  /** The language the caller's emails and pushes are written in: en, ar or fr. */
  language: string;

  /** The caller picked this language themselves, so every sign-in opens in it. */
  chosen?: boolean;
}

model UpdateNotificationProfileRequest {
  /** en, ar or fr. */
  @Onkt.required
  language: string;

  /**
   * True when the caller picked the language. Without it the language is only
   * the one on their screen: it is kept until they pick one, and never replaces
   * a pick.
   */
  chosen?: boolean;
}

model UpdateNotificationProfileResponse {
  message: string;
}

model GetPushConfigRequest {}

model GetPushConfigResponse {
  /** This server sends pushes. When false, the Push column stays "Soon". */
  enabled: boolean;

  /** The VAPID public key browsers subscribe with; empty when push is off. */
  public_key: string;
}

model RegisterPushSubscriptionRequest {
  /** The push service URL the browser gave; it must be a known push service. */
  @Onkt.required
  endpoint: string;

  @Onkt.required
  p256dh: string;

  @Onkt.required
  auth: string;
}

model RegisterPushSubscriptionResponse {
  message: string;
}

model RemovePushSubscriptionRequest {
  @Onkt.required
  endpoint: string;
}

model RemovePushSubscriptionResponse {
  message: string;
}
