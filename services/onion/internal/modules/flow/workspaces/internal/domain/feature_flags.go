package domain

// Feature flag keys of Flow features that ship switched off and are turned on
// per business or user through the platform's feature flags. The portal
// gates the same keys (FLAG_KEYS in clients/packages/config/src/flags.ts).
const (
	FeatureLabelCreate = "app.flow.labelCreate"
	FeaturePreviews    = "app.flow.previews"
	FeatureReleases    = "app.flow.releases"
	FeatureChangelog   = "app.flow.changelog"
)
