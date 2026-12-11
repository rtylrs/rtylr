package infrastructure

import (
	"context"
	"encoding/json"
	"strconv"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/application/identity"
	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/domain"
	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/infrastructure/persistence/sqlc"
	"github.com/voxire/onion/internal/platform/logger"
)

func mapWorkloadMemberTasks(rows []sqlc.GetTeamWorkloadMemberTasksRow) []domain.Task {
	tasks := make([]domain.Task, 0, len(rows))
	for _, row := range rows {
		t := domain.Task{
			ID:          row.ID,
			ProjectID:   row.ProjectID,
			WorkspaceID: row.WorkspaceID,
			OwnerID:     row.OwnerID,
			Title:       row.Title,
			Description: row.Description.String,
			Status:      string(row.Status.FlowTasksStatus),
			Priority:    string(row.Priority.FlowTasksPriority),
			ReporterID:  row.ReporterID,
			SortOrder:   int(row.SortOrder.Int32),
			Archived:    row.Archived.Bool,
			CreatedAt:   row.CreatedAt.Time,
			UpdatedAt:   row.UpdatedAt.Time,
			Identifier:  "T-" + strconv.FormatInt(row.ID, 10),
		}
		if row.ParentTaskID.Valid {
			t.ParentTaskID = &row.ParentTaskID.Int64
		}
		if row.SectionID.Valid {
			t.SectionID = &row.SectionID.Int64
		}
		if row.AssigneeID.Valid {
			t.AssigneeID = &row.AssigneeID.Int64
		}
		if row.DueDate.Valid {
			t.DueDate = &row.DueDate.Time
		}
		if row.StartDate.Valid {
			t.StartDate = &row.StartDate.Time
		}
		if row.CompletedAt.Valid {
			t.CompletedAt = &row.CompletedAt.Time
		}
		if row.EstimatedHours.Valid {
			if f, parseErr := strconv.ParseFloat(row.EstimatedHours.String, 64); parseErr == nil {
				t.EstimatedHours = &f
			}
		}
		if row.ActualHours.Valid {
			if f, parseErr := strconv.ParseFloat(row.ActualHours.String, 64); parseErr == nil {
				t.ActualHours = &f
			}
		}
		if len(row.Labels) > 0 {
			if err := json.Unmarshal(row.Labels, &t.Labels); err != nil {
				logger.Global().Warn("failed to parse task labels JSON from database",
					logger.Any("task_id", row.ID), logger.Error(err))
			}
		}
		tasks = append(tasks, t)
	}
	return tasks
}

// ─────────────────────────────────────────────
// Roadmap (derived from projects + milestones)
// ─────────────────────────────────────────────

func (r *Repository) GetRoadmap(ctx context.Context, workspaceID, limit, offset int64) ([]domain.Project, int64, error) {
	total, err := r.queries.CountRoadmapProjects(ctx, workspaceID)
	if err != nil {
		logger.Ctx(ctx).Error("CountRoadmapProjects failed", logger.Error(err))
		return nil, 0, err
	}

	rows, err := r.queries.GetRoadmap(ctx, sqlc.GetRoadmapParams{
		WorkspaceID: workspaceID,
		Limit:       int32(limit),  // #nosec G115 -- Reviewed width conversion uses validated application limits and the established database or contract field width.
		Offset:      int32(offset), // #nosec G115 -- Reviewed width conversion uses validated application limits and the established database or contract field width.
	})
	if err != nil {
		logger.Ctx(ctx).Error("GetRoadmap failed", logger.Error(err))
		return nil, 0, err
	}

	projects := make([]domain.Project, 0, len(rows))
	for _, row := range rows {
		p := domain.Project{
			ID:          row.ID,
			WorkspaceID: row.WorkspaceID,
			OwnerID:     row.OwnerID,
			Name:        row.Name,
			Description: row.Description.String,
			Icon:        row.Icon.String,
			Color:       row.Color.String,
			Status:      string(row.Status.FlowProjectsStatus),
			CreatedBy:   row.CreatedBy,
			CreatedAt:   row.CreatedAt.Time,
			UpdatedAt:   row.UpdatedAt.Time,
		}
		if row.StartDate.Valid {
			p.StartDate = &row.StartDate.Time
		}
		if row.DueDate.Valid {
			p.DueDate = &row.DueDate.Time
		}
		projects = append(projects, p)
	}
	return projects, total, nil
}

// ─────────────────────────────────────────────
// Notifications
// ─────────────────────────────────────────────

// FillNotificationActors sets each notification's actor name, and its
// initials, from the actor's current profile in the business.
func (r *Repository) FillNotificationActors(ctx context.Context, businessID int64, notifications []domain.Notification) error {
	keys := make([]identity.IdentityKey, 0, len(notifications))
	for _, n := range notifications {
		if n.ActorID != nil {
			keys = append(keys, identity.IdentityKey{BusinessID: businessID, UserID: *n.ActorID})
		}
	}
	profiles, err := r.readIdentities(ctx, keys)
	if err != nil {
		return err
	}
	for i := range notifications {
		if notifications[i].ActorID == nil {
			continue
		}
		name := displayName(profiles[identity.IdentityKey{BusinessID: businessID, UserID: *notifications[i].ActorID}])
		notifications[i].ActorName = name
		if notifications[i].ActorInitials == "" {
			notifications[i].ActorInitials = initialsOf(name)
		}
	}
	return nil
}

// ─────────────────────────────────────────────
// User Settings
// ─────────────────────────────────────────────
