package infrastructure

import (
	"context"
	"database/sql"
	"errors"

	"github.com/voxire/onion/internal/modules/recruit/careers/internal/domain"
	"github.com/voxire/onion/internal/modules/recruit/careers/internal/infrastructure/persistence/sqlc"
)

var ErrFormFieldNotFound = domain.ErrFormFieldNotFound

func (r *Repository) ListFormFields(ctx context.Context, businessID, careerID int64) ([]domain.FormField, error) {
	rows, err := r.queries.ListFormFields(ctx, sqlc.ListFormFieldsParams{
		BusinessID: businessID,
		CareerID:   careerID,
	})
	if err != nil {
		return nil, err
	}
	return formFieldsFromRows(rows), nil
}

func (r *Repository) ListFormFieldsByCareer(ctx context.Context, careerID int64) ([]domain.FormField, error) {
	rows, err := r.queries.ListFormFieldsByCareer(ctx, careerID)
	if err != nil {
		return nil, err
	}
	return formFieldsFromCareerRows(rows), nil
}

// changeQuestions runs write on the questions of a posting. With draftOnly the
// posting stays locked until the write is stored, so nobody can publish it
// between the check and the write.
func (r *Repository) changeQuestions(ctx context.Context, businessID, careerID int64, draftOnly bool, write func(*sqlc.Queries) error) error {
	if !draftOnly {
		return write(r.queries)
	}
	tx, err := r.pool.BeginTx(ctx, nil)
	if err != nil {
		return err
	}
	defer func() { _ = tx.Rollback() }()

	queries := r.queries.WithTx(tx)
	live, err := queries.LockCareerForQuestions(ctx, sqlc.LockCareerForQuestionsParams{ID: careerID, BusinessID: businessID})
	if errors.Is(err, sql.ErrNoRows) {
		return domain.ErrCareerNotFound
	}
	if err != nil {
		return err
	}
	if live {
		return domain.ErrCareerLive
	}
	if err := write(queries); err != nil {
		return err
	}
	return tx.Commit()
}

func (r *Repository) CreateFormField(ctx context.Context, in domain.FormFieldInput) (int64, error) {
	var id int64
	err := r.changeQuestions(ctx, in.BusinessID, in.CareerID, in.DraftOnly, func(queries *sqlc.Queries) error {
		result, err := queries.CreateFormField(ctx, sqlc.CreateFormFieldParams{
			CareerID:    in.CareerID,
			OwnerID:     in.OwnerID,
			BusinessID:  in.BusinessID,
			Kind:        in.Kind,
			Label:       in.Label,
			Placeholder: nullStr(in.Placeholder),
			Required:    in.Required,
			OptionsJson: jsonBytesFromString(in.OptionsJSON),
			Position:    in.Position,
		})
		if err != nil {
			return err
		}
		id, err = result.LastInsertId()
		return err
	})
	return id, err
}

// UpdateFormField expects in.CareerID to be the posting the stored field
// belongs to.
func (r *Repository) UpdateFormField(ctx context.Context, in domain.FormFieldInput) error {
	return r.changeQuestions(ctx, in.BusinessID, in.CareerID, in.DraftOnly, func(queries *sqlc.Queries) error {
		return queries.UpdateFormField(ctx, sqlc.UpdateFormFieldParams{
			Kind:        in.Kind,
			Label:       in.Label,
			Placeholder: nullStr(in.Placeholder),
			Required:    in.Required,
			OptionsJson: jsonBytesFromString(in.OptionsJSON),
			Position:    in.Position,
			ID:          in.ID,
			BusinessID:  in.BusinessID,
		})
	})
}

func (r *Repository) DeleteFormField(ctx context.Context, field domain.FormField, draftOnly bool) error {
	return r.changeQuestions(ctx, field.BusinessID, field.CareerID, draftOnly, func(queries *sqlc.Queries) error {
		result, err := queries.DeleteFormField(ctx, sqlc.DeleteFormFieldParams{
			ID:         field.ID,
			BusinessID: field.BusinessID,
		})
		if err != nil {
			return err
		}
		rows, err := result.RowsAffected()
		if err != nil {
			return err
		}
		if rows == 0 {
			return ErrFormFieldNotFound
		}
		return nil
	})
}

func (r *Repository) GetFormField(ctx context.Context, businessID, fieldID int64) (domain.FormField, error) {
	row, err := r.queries.GetFormField(ctx, sqlc.GetFormFieldParams{
		ID:         fieldID,
		BusinessID: businessID,
	})
	if err != nil {
		if errors.Is(err, sql.ErrNoRows) {
			return domain.FormField{}, ErrFormFieldNotFound
		}
		return domain.FormField{}, err
	}
	return formFieldFromRow(row), nil
}

func formFieldsFromRows(rows []sqlc.ListFormFieldsRow) []domain.FormField {
	out := make([]domain.FormField, 0, len(rows))
	for _, row := range rows {
		out = append(out, formFieldFromListRow(row))
	}
	return out
}

func formFieldsFromCareerRows(rows []sqlc.ListFormFieldsByCareerRow) []domain.FormField {
	out := make([]domain.FormField, 0, len(rows))
	for _, row := range rows {
		out = append(out, formFieldFromCareerRow(row))
	}
	return out
}

func formFieldFromListRow(row sqlc.ListFormFieldsRow) domain.FormField {
	return domain.FormField{
		ID:          row.ID,
		CareerID:    row.CareerID,
		OwnerID:     row.OwnerID,
		BusinessID:  row.BusinessID,
		Kind:        row.Kind,
		Label:       row.Label,
		Placeholder: row.Placeholder,
		Required:    row.Required,
		OptionsJSON: interfaceToString(row.OptionsJson),
		Position:    row.Position,
		CreatedAt:   nullTimeValue(row.CreatedAt),
		UpdatedAt:   nullTimeValue(row.UpdatedAt),
	}
}

func formFieldFromCareerRow(row sqlc.ListFormFieldsByCareerRow) domain.FormField {
	return domain.FormField{
		ID:          row.ID,
		CareerID:    row.CareerID,
		OwnerID:     row.OwnerID,
		BusinessID:  row.BusinessID,
		Kind:        row.Kind,
		Label:       row.Label,
		Placeholder: row.Placeholder,
		Required:    row.Required,
		OptionsJSON: interfaceToString(row.OptionsJson),
		Position:    row.Position,
		CreatedAt:   nullTimeValue(row.CreatedAt),
		UpdatedAt:   nullTimeValue(row.UpdatedAt),
	}
}

func formFieldFromRow(row sqlc.GetFormFieldRow) domain.FormField {
	return domain.FormField{
		ID:          row.ID,
		CareerID:    row.CareerID,
		OwnerID:     row.OwnerID,
		BusinessID:  row.BusinessID,
		Kind:        row.Kind,
		Label:       row.Label,
		Placeholder: row.Placeholder,
		Required:    row.Required,
		OptionsJSON: interfaceToString(row.OptionsJson),
		Position:    row.Position,
		CreatedAt:   nullTimeValue(row.CreatedAt),
		UpdatedAt:   nullTimeValue(row.UpdatedAt),
	}
}
