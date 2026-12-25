import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace flow.project.v2;

/**
 * ProjectService is business-scoped: every operation resolves the caller's
 * business from auth. Delete is a recycle-bin archive; permanent deletion
 * happens by retention policy or through purgeProject.
 */
@route("/flow/project/v2")
interface ProjectService {
  @get
  @route("/projects/{id}")
  getProject(...GetProjectRequest): GetProjectResponse;

  @get
  @route("/projects")
  listProjects(...ListProjectsRequest): ListProjectsResponse;

  @post
  @route("/projects")
  createProject(...CreateProjectRequest): CreateProjectResponse;

  @put
  @route("/projects/{id}")
  updateProject(...UpdateProjectRequest): UpdateProjectResponse;

  /**
   * archiveProject moves the project to the recycle bin. It is reversible via
   * restoreProject until purge_at passes.
   */
  @delete
  @route("/projects/{id}")
  archiveProject(...ArchiveProjectRequest): ArchiveProjectResponse;

  @put
  @route("/projects/visibility")
  setProjectVisibility(
    ...SetProjectVisibilityRequest,
  ): SetProjectVisibilityResponse;

  /**
   * setProjectDeveloperMode turns developer features on or off for a project.
   * Requires project admin; the My Tasks bucket cannot be switched.
   */
  @put
  @route("/projects/developer-mode")
  setProjectDeveloperMode(
    ...SetProjectDeveloperModeRequest,
  ): SetProjectDeveloperModeResponse;

  /**
   * setProjectPointsScale picks the scale the project's story points use.
   * Requires project admin. Points already set are kept.
   */
  @put
  @route("/projects/points-scale")
  setProjectPointsScale(...SetProjectPointsScaleRequest): SetProjectPointsScaleResponse;

  @get
  @route("/projects/archived")
  listArchivedProjects(
    ...ListArchivedProjectsRequest,
  ): ListArchivedProjectsResponse;

  @put
  @route("/projects/archived/restore")
  restoreProject(...RestoreProjectRequest): RestoreProjectResponse;

  /**
   * purgeProject immediately and irreversibly deletes an archived project and
   * everything inside it, including attachment files. Server-gated to the
   * project creator and business admins.
   */
  @delete
  @route("/projects/purged/{id}")
  purgeProject(...PurgeProjectRequest): PurgeProjectResponse;

  @get
  @route("/projects/columns")
  listProjectColumns(...ListProjectColumnsRequest): ListProjectColumnsResponse;

  @post
  @route("/projects/columns")
  createProjectColumn(
    ...CreateProjectColumnRequest,
  ): CreateProjectColumnResponse;

  @put
  @route("/projects/columns/{id}")
  updateProjectColumn(
    ...UpdateProjectColumnRequest,
  ): UpdateProjectColumnResponse;

  @delete
  @route("/projects/columns/{id}")
  deleteProjectColumn(
    ...DeleteProjectColumnRequest,
  ): DeleteProjectColumnResponse;

  @put
  @route("/projects/columns/move")
  moveTaskToColumn(...MoveTaskToColumnRequest): MoveTaskToColumnResponse;

  @get
  @route("/projects/members")
  listProjectMembers(...ListProjectMembersRequest): ListProjectMembersResponse;

  @post
  @route("/projects/members")
  addProjectMember(...AddProjectMemberRequest): AddProjectMemberResponse;

  @delete
  @route("/projects/members")
  removeProjectMember(
    ...RemoveProjectMemberRequest,
  ): RemoveProjectMemberResponse;

  @put
  @route("/projects/members/role")
  updateProjectMemberRole(
    ...UpdateProjectMemberRoleRequest,
  ): UpdateProjectMemberRoleResponse;

  @post
  @route("/projects/members/invite")
  inviteProjectMember(
    ...InviteProjectMemberRequest,
  ): InviteProjectMemberResponse;

  @put
  @route("/projects/transfer")
  transferProjectOwnership(
    ...TransferProjectOwnershipRequest,
  ): TransferProjectOwnershipResponse;

  /**
   * getProjectLabourCost returns the labour cost of billable logged time on a
   * project. Requires admin on the project: it exposes aggregate spend, and
   * the aggregate is derived from HR rates that must not leak through Flow.
   */
  @get
  @route("/projects/{id}/labour-cost")
  getProjectLabourCost(
    ...GetProjectLabourCostRequest,
  ): GetProjectLabourCostResponse;

  /**
   * listProjectReleases returns the project's releases, newest first, with
   * the tasks each shipped (T-378). Anyone who may open the project may call
   * it.
   */
  @get
  @route("/projects/{id}/releases")
  listProjectReleases(
    ...ListProjectReleasesRequest,
  ): ListProjectReleasesResponse;

  /**
   * createProjectRelease is "Mark released": project members record that
   * tasks shipped in a version. Tasks already in a release are skipped.
   */
  @post
  @route("/projects/releases")
  createProjectRelease(
    ...CreateProjectReleaseRequest,
  ): CreateProjectReleaseResponse;

  /**
   * deleteProjectRelease undoes a release (T-378): its tasks are unreleased
   * and can ship in a later one. Project members may call it.
   */
  @delete
  @route("/projects/releases/{id}")
  deleteProjectRelease(
    ...DeleteProjectReleaseRequest,
  ): DeleteProjectReleaseResponse;

  /**
   * getReleaseChangelog returns a release's saved changelog (T-382). Anyone
   * who may open the project reads the client version; the internal one is
   * for project members and above.
   */
  @get
  @route("/projects/releases/{id}/changelog")
  getReleaseChangelog(
    ...GetReleaseChangelogRequest,
  ): GetReleaseChangelogResponse;

  /** saveReleaseChangelog stores a release's edited changelogs (T-382). Project members may call it. */
  @put
  @route("/projects/releases/{id}/changelog")
  saveReleaseChangelog(
    ...SaveReleaseChangelogRequest,
  ): SaveReleaseChangelogResponse;

  /** setReleaseTaskInternal marks a released task internal only, leaving it out of the client changelog. */
  @put
  @route("/projects/releases/{id}/internal")
  setReleaseTaskInternal(
    ...SetReleaseTaskInternalRequest,
  ): SetReleaseTaskInternalResponse;

  /**
   * getProjectViewSettings returns how the caller set up one view of a
   * project: only their own settings, and only for a project they may open.
   */
  @get
  @route("/projects/{id}/view-settings/{view}")
  getProjectViewSettings(
    ...GetProjectViewSettingsRequest,
  ): GetProjectViewSettingsResponse;

  /** saveProjectViewSettings replaces the caller's settings for one view of a project. The last save wins. */
  @put
  @route("/projects/{id}/view-settings/{view}")
  saveProjectViewSettings(
    ...SaveProjectViewSettingsRequest,
  ): SaveProjectViewSettingsResponse;

  /**
   * getProjectBusiness names the caller's other business holding a project they may
   * open there. Anything else, a missing project included, is the same 404.
   */
  @get
  @route("/projects/{id}/business")
  getProjectBusiness(...GetProjectBusinessRequest): GetProjectBusinessResponse;
}
