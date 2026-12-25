import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace hub.portal.v1;

/**
 * One navigation area in display order. Hidden items keep their place so
 * showing them again puts them back where they were.
 */
model PortalArrangement {
  top: string[];

  /** Items pinned to the bottom of the app bar; empty for the sidebar. */
  bottom: string[];

  hidden: string[];

  /** False while the area follows the rtylr default. */
  customized: boolean;
}

model PortalLayout {
  rail: PortalArrangement;
  workspace: PortalArrangement;
}

model GetPortalLayoutRequest {}

model GetPortalLayoutResponse {
  layout: PortalLayout;
}

model SavePortalLayoutRequest {
  rail?: PortalArrangement;
  workspace?: PortalArrangement;
}

model SavePortalLayoutResponse {
  layout: PortalLayout;
}

model ResetPortalLayoutRequest {
  /** "rail", "workspace", or empty for both. */
  area: string;
}

model ResetPortalLayoutResponse {
  layout: PortalLayout;
}

/** What the signed-in person chose for the in-app guide markers. */
model GuidePreferences {
  enabled: boolean;

  /** Topic ids whose markers the person closed for good. */
  dismissed: string[];

  intro_seen: boolean;
}

model GetGuidePreferencesRequest {}

model GetGuidePreferencesResponse {
  guide: GuidePreferences;
}

/** Fields left out keep their saved value. */
model SaveGuidePreferencesRequest {
  enabled?: boolean;

  /** Topic ids to add to the dismissed list. */
  dismiss?: string[];

  /** Topic ids to remove from the dismissed list. */
  restore?: string[];

  /** Clears the dismissed list before dismiss is applied. */
  restore_all?: boolean;

  intro_seen?: boolean;
}

model SaveGuidePreferencesResponse {
  guide: GuidePreferences;
}
