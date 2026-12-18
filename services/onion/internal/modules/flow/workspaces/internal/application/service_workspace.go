package application

import (
	"context"
	"errors"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/domain"
	"github.com/voxire/onion/internal/platform/hubprofile"
	"github.com/voxire/onion/internal/platform/logger"
)

// IsWorkspaceMember reports whether userID owns or is on the roster of a
// workspace in businessID.
func (s *Service) IsWorkspaceMember(ctx context.Context, userID, businessID, workspaceID int64) bool {
	if _, ok := s.workspaceInBusiness(ctx, workspaceID, userID, businessID); !ok {
		return false
	}
	return s.repo.IsWorkspaceMember(ctx, userID, workspaceID)
}

// IsProjectMember reports whether userID is a member or the owner of a project
// in businessID, or a member of its workspace.
func (s *Service) IsProjectMember(ctx context.Context, userID, businessID, projectID int64) bool {
	if _, ok := s.projectInBusiness(ctx, projectID, userID, businessID); !ok {
		return false
	}
	return s.repo.IsProjectMember(ctx, userID, projectID)
}

// IsTaskMember is IsProjectMember addressed by task. A task need not belong to
// a project, so it falls back to the workspace and then to sole ownership.
func (s *Service) IsTaskMember(ctx context.Context, userID, businessID, taskID int64) bool {
	t, ok := s.taskInBusiness(ctx, taskID, userID, businessID)
	if !ok {
		return false
	}
	return s.isScopedTaskMember(ctx, t, userID)
}

func (s *Service) isScopedTaskMember(ctx context.Context, t domain.TaskScope, userID int64) bool {
	if t.ProjectID != 0 {
		return s.repo.IsProjectMember(ctx, userID, t.ProjectID)
	}
	if t.WorkspaceID != 0 {
		return s.repo.IsWorkspaceMember(ctx, userID, t.WorkspaceID)
	}
	return t.OwnerID == userID
}

// ─────────────────────────────────────────────
// Realtime topics
// ─────────────────────────────────────────────

// A topic carries no business, so the checks below read the business from the
// resource and require the user to belong to it. Someone in two businesses
// keeps both live whichever one is active.

// belongsToBusiness reports whether the central resolver knows userID in
// businessID. It fails closed when the lookup is missing or fails.
func (s *Service) belongsToBusiness(ctx context.Context, userID, businessID int64) bool {
	if s.hubProfiles == nil || userID <= 0 || businessID <= 0 {
		return false
	}
	_, err := s.hubProfiles.GetProfile(ctx, userID, businessID)
	return err == nil
}

// requireColleague refuses a person who does not belong to the business, with
// domain.ErrNotInBusiness. Skipped when no resolver is wired, which only
// happens in tests and some dev setups.
func (s *Service) requireColleague(ctx context.Context, userID, businessID int64) error {
	if s.hubProfiles == nil {
		return nil
	}
	_, err := s.hubProfiles.GetProfile(ctx, userID, businessID)
	if errors.Is(err, hubprofile.ErrUserNotFound) || errors.Is(err, hubprofile.ErrNotInBusiness) {
		return domain.ErrNotInBusiness
	}
	return err
}

// CanSubscribeWorkspace authorizes a `workspace:<id>` realtime topic.
func (s *Service) CanSubscribeWorkspace(ctx context.Context, userID, workspaceID int64) bool {
	if userID <= 0 || workspaceID <= 0 || s.repo == nil {
		return false
	}
	ownerID, businessID, err := s.repo.GetWorkspaceOwner(ctx, workspaceID)
	if err != nil {
		return false
	}
	if businessID == 0 {
		return ownerID == userID
	}
	return s.belongsToBusiness(ctx, userID, businessID) && s.repo.IsWorkspaceMember(ctx, userID, workspaceID)
}

// CanSubscribeProject authorizes a `project:<id>` realtime topic for whoever
// may open the project (canSeeProject), so every board they can open stays live.
func (s *Service) CanSubscribeProject(ctx context.Context, userID, projectID int64) bool {
	if userID <= 0 || projectID <= 0 || s.repo == nil {
		return false
	}
	p, err := s.repo.GetProjectProxyFacts(ctx, projectID)
	if err != nil {
		return false
	}
	if p.BusinessID == 0 {
		return ownsProject(p, userID)
	}
	return s.belongsToBusiness(ctx, userID, p.BusinessID) && s.canSeeProject(ctx, p, userID, p.BusinessID)
}

// CanSubscribeTask is CanSubscribeProject for a `task:<id>` topic.
func (s *Service) CanSubscribeTask(ctx context.Context, userID, taskID int64) bool {
	if userID <= 0 || taskID <= 0 || s.repo == nil {
		return false
	}
	task, err := s.repo.GetTaskByID(ctx, taskID)
	if err != nil {
		return false
	}
	t, err := s.repo.GetTaskScope(ctx, taskID, task.BusinessID)
	if err != nil {
		return false
	}
	businessID := t.BusinessID
	if businessID == 0 {
		businessID = t.WorkspaceBusinessID
		if t.ProjectID != 0 {
			businessID = t.Project.BusinessID
		}
	}
	if businessID == 0 {
		if t.ProjectID != 0 {
			return ownsProject(t.Project, userID)
		}
		return t.OwnerID == userID
	}
	return s.belongsToBusiness(ctx, userID, businessID) && s.CanReadTask(ctx, userID, businessID, taskID)
}

// ─────────────────────────────────────────────
// Authorization
// ─────────────────────────────────────────────

// Every check in this file first confirms that the resource belongs to the
// business the caller is acting in. Being an administrator there, or holding a
// member row on the resource, counts only after that. "Not in this business",
// "does not exist" and "could not be read" all answer the same way.

// matchesBusiness compares a row's business with the active one. A row that
// records no business is open to its own owner alone.
func matchesBusiness(rowBusinessID, businessID int64, ownsRow bool) bool {
	if rowBusinessID == 0 {
		return ownsRow
	}
	return rowBusinessID == businessID
}

func ownsProject(p domain.Project, userID int64) bool {
	return p.OwnerID == userID || p.CreatedBy == userID
}

// projectInBusiness returns the project's access facts, or false when userID
// cannot reach it from businessID.
func (s *Service) projectInBusiness(ctx context.Context, projectID, userID, businessID int64) (domain.Project, bool) {
	if projectID <= 0 || userID <= 0 || businessID <= 0 || s.repo == nil {
		return domain.Project{}, false
	}
	p, err := s.repo.GetProjectProxyFacts(ctx, projectID)
	if err != nil || !matchesBusiness(p.BusinessID, businessID, ownsProject(p, userID)) {
		return domain.Project{}, false
	}
	return p, true
}

// workspaceInBusiness is projectInBusiness for a workspace. It returns the
// workspace's owner.
func (s *Service) workspaceInBusiness(ctx context.Context, workspaceID, userID, businessID int64) (int64, bool) {
	if workspaceID <= 0 || userID <= 0 || businessID <= 0 || s.repo == nil {
		return 0, false
	}
	ownerID, workspaceBusinessID, err := s.repo.GetWorkspaceOwner(ctx, workspaceID)
	if err != nil || !matchesBusiness(workspaceBusinessID, businessID, ownerID == userID) {
		return 0, false
	}
	return ownerID, true
}

// taskInBusiness is projectInBusiness for a task. The task and its project must
// both belong. A task stamped with the active business also counts when its
// project records no business, so work filed in an old My Tasks bucket stays
// open to the people on it.
func (s *Service) taskInBusiness(ctx context.Context, taskID, userID, businessID int64) (domain.TaskScope, bool) {
	if taskID <= 0 || userID <= 0 || businessID <= 0 || s.repo == nil {
		return domain.TaskScope{}, false
	}
	t, err := s.repo.GetTaskScope(ctx, taskID, businessID)
	if err != nil || (t.BusinessID != 0 && t.BusinessID != businessID) {
		return domain.TaskScope{}, false
	}
	if t.ProjectID != 0 {
		if t.Project.ID == 0 {
			return domain.TaskScope{}, false
		}
		stamped := t.BusinessID == businessID
		return t, matchesBusiness(t.Project.BusinessID, businessID, stamped || ownsProject(t.Project, userID))
	}
	rowBusinessID := t.BusinessID
	if rowBusinessID == 0 {
		rowBusinessID = t.WorkspaceBusinessID
	}
	return t, matchesBusiness(rowBusinessID, businessID, t.OwnerID == userID)
}

// projectRoleFor resolves a caller's effective role on a project already
// confirmed to be in businessID, or "" when they hold none.
//
// A flow_project_members row is only one of three ways to reach a project: the
// owner and any member of the project's workspace reach it without one.
// Ownership comes first, since a transfer can leave the new owner's older role
// in their row; the workspace roster comes last.
func (s *Service) projectRoleFor(ctx context.Context, p domain.Project, userID, businessID int64) string {
	if p.OwnerID == userID {
		return domain.FlowRoleAdmin
	}
	if role, err := s.repo.GetProjectMemberRole(ctx, p.ID, userID); err == nil && role != "" {
		return role
	}
	// A department manager gets member-equivalent rights on a project someone
	// reporting to them is involved in (M3). Member and not admin: admin would
	// let them archive or transfer a project nobody added them to.
	if s.orgchart != nil && s.managesSomeoneOn(ctx, p, userID, businessID) {
		return domain.FlowRoleMember
	}
	return s.rosterRoleFor(ctx, p.WorkspaceID, userID)
}

// rosterRoleFor resolves a caller's role through the workspace of a project or
// task already confirmed to be in the active business.
func (s *Service) rosterRoleFor(ctx context.Context, workspaceID, userID int64) string {
	if workspaceID == 0 {
		return ""
	}
	ownerID, _, err := s.repo.GetWorkspaceOwner(ctx, workspaceID)
	if err != nil {
		return ""
	}
	return s.workspaceRoleFor(ctx, workspaceID, ownerID, userID)
}

// workspaceRoleFor resolves a caller's role on a workspace whose owner is
// known. The owner holds no flow_workspace_members row.
func (s *Service) workspaceRoleFor(ctx context.Context, workspaceID, ownerID, userID int64) string {
	if ownerID == userID {
		return domain.FlowRoleAdmin
	}
	role, err := s.repo.GetUserWorkspaceRole(ctx, workspaceID, userID)
	if err != nil {
		return ""
	}
	return role
}

// hubProfileBypasses reports whether central Flow access permits business-wide
// visibility: the business owner, an admin, or a Flow Admin holding
// flow:team:manage. It lets them open any non-personal project in the business
// (businessWideOpens) and see its reporting. It grants no write by itself; only
// the owner and admins pass RequireProjectRole above viewer without a role.
func (s *Service) hubProfileBypasses(ctx context.Context, userID, businessID int64) bool {
	if s.hubProfiles == nil {
		return false
	}
	profile, err := s.hubProfiles.GetProfile(ctx, userID, businessID)
	if err != nil {
		return false
	}
	if profile.EffectiveAccess == nil {
		return false
	}
	if profile.EffectiveAccess.IsOwner || profile.EffectiveAccess.IsAdmin {
		return true
	}
	for _, app := range profile.EffectiveAccess.Apps {
		if app.AppID != "flow" {
			continue
		}
		for _, permission := range app.Permissions {
			if permission == "flow:team:manage" {
				return true
			}
		}
	}
	return false
}

func (s *Service) isBusinessAdministrator(ctx context.Context, userID, businessID int64) bool {
	if s.hubProfiles == nil || userID <= 0 || businessID <= 0 {
		return false
	}
	profile, err := s.hubProfiles.GetProfile(ctx, userID, businessID)
	return err == nil && profile.EffectiveAccess != nil && (profile.EffectiveAccess.IsOwner || profile.EffectiveAccess.IsAdmin)
}

// RequireProjectRole reports whether userID holds at least minRole on a project
// of businessID, returning domain.ErrUnauthorized when they do not.
//
// A viewer check, which only ever gates a read, also admits anyone who may open
// the project (canSeeProject), so a Flow Admin who opens a private project they
// are not on can read its statuses, columns and task details. It is viewer only
// and never widens a member or admin check: opening a project gives no write.
func (s *Service) RequireProjectRole(ctx context.Context, projectID, userID, businessID int64, minRole string) error {
	_, err := s.ProjectForRole(ctx, projectID, userID, businessID, minRole)
	return err
}

// ProjectForRole is RequireProjectRole that also returns the project.
func (s *Service) ProjectForRole(ctx context.Context, projectID, userID, businessID int64, minRole string) (domain.Project, error) {
	p, ok := s.projectInBusiness(ctx, projectID, userID, businessID)
	if !ok {
		return domain.Project{}, domain.ErrUnauthorized
	}
	if err := s.requireRoleOnProject(ctx, p, userID, businessID, minRole); err != nil {
		return domain.Project{}, err
	}
	return p, nil
}

// ColleagueName is the name of someone in the business, or "" when no profile
// lookup is wired.
func (s *Service) ColleagueName(ctx context.Context, userID, businessID int64) (string, error) {
	if s.hubProfiles == nil {
		return "", nil
	}
	profile, err := s.hubProfiles.GetProfile(ctx, userID, businessID)
	if err != nil {
		return "", err
	}
	if profile.FullName != "" {
		return profile.FullName, nil
	}
	return profile.Email, nil
}

func (s *Service) requireRoleOnProject(ctx context.Context, p domain.Project, userID, businessID int64, minRole string) error {
	if s.isBusinessAdministrator(ctx, userID, businessID) {
		return nil
	}
	if domain.RoleAllows(s.projectRoleFor(ctx, p, userID, businessID), minRole) {
		return nil
	}
	if minRole == domain.FlowRoleViewer && s.canSeeProject(ctx, p, userID, businessID) {
		return nil
	}
	return domain.ErrUnauthorized
}

// RequireWorkspaceRole reports whether userID holds at least minRole on a
// workspace of businessID, including the owner who has no membership row.
func (s *Service) RequireWorkspaceRole(ctx context.Context, workspaceID, userID, businessID int64, minRole string) error {
	ownerID, ok := s.workspaceInBusiness(ctx, workspaceID, userID, businessID)
	if !ok {
		return domain.ErrUnauthorized
	}
	if s.isBusinessAdministrator(ctx, userID, businessID) {
		return nil
	}
	if domain.RoleAllows(s.workspaceRoleFor(ctx, workspaceID, ownerID, userID), minRole) {
		return nil
	}
	return domain.ErrUnauthorized
}

// RequireTaskRole is RequireProjectRole addressed by task rather than project.
// A task need not belong to a project, so the fallback order mirrors
// IsTaskMember: project, then workspace, then sole ownership.
func (s *Service) RequireTaskRole(ctx context.Context, taskID, userID, businessID int64, minRole string) error {
	t, ok := s.taskInBusiness(ctx, taskID, userID, businessID)
	if !ok {
		return domain.ErrUnauthorized
	}
	if t.ProjectID != 0 {
		return s.requireRoleOnProject(ctx, t.Project, userID, businessID, minRole)
	}
	if s.isBusinessAdministrator(ctx, userID, businessID) {
		return nil
	}
	if t.WorkspaceID != 0 {
		if domain.RoleAllows(s.rosterRoleFor(ctx, t.WorkspaceID, userID), minRole) {
			return nil
		}
		return domain.ErrUnauthorized
	}
	if t.OwnerID == userID {
		return nil
	}
	return domain.ErrUnauthorized
}

// RequireCommentRole authorizes against the project owning a comment's task.
func (s *Service) RequireCommentRole(ctx context.Context, commentID, userID, businessID int64, minRole string) error {
	taskID, err := s.repo.GetCommentTaskID(ctx, commentID)
	if err != nil {
		return domain.ErrUnauthorized
	}
	return s.RequireTaskRole(ctx, taskID, userID, businessID, minRole)
}

// RequireAttachmentRole authorizes against the project owning an attachment's task.
func (s *Service) RequireAttachmentRole(ctx context.Context, attachmentID, userID, businessID int64, minRole string) error {
	taskID, err := s.repo.GetAttachmentTaskID(ctx, attachmentID)
	if err != nil {
		return domain.ErrUnauthorized
	}
	return s.RequireTaskRole(ctx, taskID, userID, businessID, minRole)
}

// RequireAttachmentDelete authorizes removing an attachment. The person who
// uploaded it may remove it with the member access it took to attach it;
// removing anyone else's needs admin on the project. Before this, only admins
// could remove any attachment, so a member's own upload showed a remove
// button the server always refused.
func (s *Service) RequireAttachmentDelete(ctx context.Context, attachmentID, userID, businessID int64) error {
	taskID, uploadedBy, err := s.repo.GetAttachmentUploader(ctx, attachmentID)
	if err != nil {
		return domain.ErrUnauthorized
	}
	minRole := domain.FlowRoleAdmin
	if uploadedBy == userID {
		minRole = domain.FlowRoleMember
	}
	return s.RequireTaskRole(ctx, taskID, userID, businessID, minRole)
}

// RequireTimeLogRole authorizes against the project owning a time log's task.
func (s *Service) RequireTimeLogRole(ctx context.Context, timeLogID, userID, businessID int64, minRole string) error {
	taskID, err := s.repo.GetTimeLogTaskID(ctx, timeLogID)
	if err != nil {
		return domain.ErrUnauthorized
	}
	return s.RequireTaskRole(ctx, taskID, userID, businessID, minRole)
}

// ─────────────────────────────────────────────
// Projects
// ─────────────────────────────────────────────

func (s *Service) ListProjects(ctx context.Context, workspaceID, businessID, limit, offset int64) ([]domain.Project, int64, error) {
	return s.repo.GetProjectsByWorkspace(ctx, workspaceID, businessID, limit, offset)
}

func (s *Service) CreateProject(ctx context.Context, input domain.ProjectInput) (domain.Project, error) {
	defer invalidateWorkspacesScope(ctx, input.BusinessID)
	// Ownerless projects break RequireProjectRole's ownership fallback, so the
	// service owns this invariant instead of trusting every caller.
	if input.OwnerID == 0 {
		input.OwnerID = input.CreatedBy
	}
	if input.Visibility == "" {
		input.Visibility = domain.VisibilityPrivate
	}
	if !domain.ValidVisibility(input.Visibility) {
		return domain.Project{}, errors.New("invalid project visibility")
	}
	id, err := s.repo.CreateProject(ctx, input)
	if err != nil {
		return domain.Project{}, err
	}

	// The owner keeps access through the ownership fallback either way, so a
	// failed insert only costs the Members list its first row.
	if err := s.repo.AddProjectMember(ctx, domain.AddProjectMemberInput{
		ProjectID:  id,
		BusinessID: input.BusinessID,
		UserID:     input.OwnerID,
		Role:       domain.FlowRoleAdmin,
		AddedBy:    input.CreatedBy,
	}); err != nil {
		logger.Ctx(ctx).Warn("add project owner as member failed", logger.Error(err))
	}

	// Seed default columns for every new project
	_ = s.repo.SeedDefaultColumns(ctx, id, input.WorkspaceID, input.CreatedBy)

	return domain.Project{
		ID:            id,
		WorkspaceID:   input.WorkspaceID,
		OwnerID:       input.OwnerID,
		BusinessID:    input.BusinessID,
		Name:          input.Name,
		Description:   input.Description,
		Icon:          input.Icon,
		Color:         input.Color,
		Status:        "active",
		Visibility:    input.Visibility,
		IsPersonal:    input.IsPersonal,
		DeveloperMode: input.DeveloperMode && !input.IsPersonal,
		StartDate:     input.StartDate,
		DueDate:       input.DueDate,
		CreatedBy:     input.CreatedBy,
	}, nil
}
