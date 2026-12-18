package team

import (
	"context"
	"errors"
	"fmt"

	"github.com/voxire/onion/internal/modules/organization/team/internal/application"
	"github.com/voxire/onion/internal/modules/organization/team/internal/domain"
	"github.com/voxire/onion/internal/platform/hubprofile"
)

type hubProfileResolver struct {
	service *application.Service
}

func (r *hubProfileResolver) GetProfile(ctx context.Context, userID, businessID int64) (hubprofile.Profile, error) {
	profile, err := r.service.GetMyProfile(ctx, userID, businessID)
	if err != nil {
		if errors.Is(err, domain.ErrUserNotFound) {
			return hubprofile.Profile{}, hubprofile.ErrUserNotFound
		}
		if errors.Is(err, domain.ErrForbidden) {
			return hubprofile.Profile{}, fmt.Errorf("%w: %w", hubprofile.ErrNotInBusiness, err)
		}
		return hubprofile.Profile{}, err
	}

	return hubprofile.Profile{
		ID:                 profile.ID,
		Email:              profile.Email,
		FullName:           profile.FullName,
		BusinessID:         profile.BusinessID,
		BusinessName:       profile.BusinessName,
		IsConsoleAdmin:     profile.IsConsoleAdmin,
		Onboarded:          profile.Onboarded,
		EffectiveAccess:    profile.EffectiveAccess,
		ProvisioningStatus: profile.ProvisioningStatus,
	}, nil
}

func NewHubProfileResolver(service *application.Service) hubprofile.Resolver {
	return &hubProfileResolver{service: service}
}
