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
}

model ListNotificationsResponse {
  notifications: Notification[];
  next_cursor: string;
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
