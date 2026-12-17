package api

import (
	"context"
	"errors"
	"fmt"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/recruit/careers/internal/application"
	"github.com/voxire/onion/internal/modules/recruit/careers/internal/domain"
	"github.com/voxire/onion/internal/testutil"
)

// Someone who may only change drafts saves a question while a colleague
// publishes the posting. The save waits for the publication and is refused.
func TestDraftQuestionsWaitForAPublication(t *testing.T) {
	const business, other = int64(918401), int64(918402)
	db := testutil.OpenDB(t)
	ctx := context.Background()
	service := newCareersTestService(db)
	t.Cleanup(func() {
		_, _ = db.ExecContext(ctx, `DELETE FROM careers_form_fields WHERE business_id IN (?, ?)`, business, other)
		_, _ = db.ExecContext(ctx, `DELETE FROM careers WHERE business_id IN (?, ?)`, business, other)
	})

	question := func(career int64) domain.FormFieldInput {
		return domain.FormFieldInput{
			CareerID: career, OwnerID: business, BusinessID: business,
			Kind: "text", Label: "Why us?", Position: 1, DraftOnly: true,
		}
	}
	for _, tc := range []struct {
		name  string
		write func(career, field int64) error
	}{
		{"add", func(career, _ int64) error {
			_, err := service.CreateFormField(ctx, question(career))
			return err
		}},
		{"change", func(career, field int64) error {
			in := question(career)
			in.ID, in.Label = field, "Changed"
			return service.UpdateFormField(ctx, in)
		}},
		{"remove", func(_, field int64) error {
			return service.DeleteFormField(ctx, business, field, true)
		}},
	} {
		t.Run(tc.name, func(t *testing.T) {
			career, err := service.CreateCareer(ctx, domain.RecruitCareerInput{
				OwnerID: business, BusinessID: business, Title: "Barista",
				Slug: fmt.Sprintf("draft-lock-%s-%d", tc.name, time.Now().UnixNano()),
			})
			if err != nil {
				t.Fatalf("create posting: %v", err)
			}
			field, err := service.CreateFormField(ctx, question(career.ID))
			if err != nil {
				t.Fatalf("add a question to a draft: %v", err)
			}

			publication, err := db.BeginTx(ctx, nil)
			if err != nil {
				t.Fatalf("begin: %v", err)
			}
			defer func() { _ = publication.Rollback() }()
			if _, err := publication.ExecContext(ctx, `UPDATE careers SET is_published = 1 WHERE id = ? AND business_id = ?`, career.ID, business); err != nil {
				t.Fatalf("publish: %v", err)
			}

			saved := make(chan error, 1)
			go func() { saved <- tc.write(career.ID, field) }()
			select {
			case err := <-saved:
				t.Fatalf("the save did not wait for the publication: %v", err)
			case <-time.After(500 * time.Millisecond):
			}
			if err := publication.Commit(); err != nil {
				t.Fatalf("commit: %v", err)
			}
			if err := <-saved; !errors.Is(err, application.ErrCareerLive) {
				t.Errorf("save after the publication = %v, want ErrCareerLive", err)
			}

			fields, err := service.ListFormFields(ctx, business, career.ID)
			if err != nil || len(fields) != 1 || fields[0].Label != "Why us?" {
				t.Errorf("questions of the live posting = %+v (%v), want the first one unchanged", fields, err)
			}
		})
	}

	// Another business cannot reach the posting or its question, draft or not.
	career, err := service.CreateCareer(ctx, domain.RecruitCareerInput{
		OwnerID: business, BusinessID: business, Title: "Barista", Slug: fmt.Sprintf("draft-lock-%d", time.Now().UnixNano()),
	})
	if err != nil {
		t.Fatalf("create posting: %v", err)
	}
	field, err := service.CreateFormField(ctx, question(career.ID))
	if err != nil {
		t.Fatalf("add a question: %v", err)
	}
	for _, draftOnly := range []bool{true, false} {
		in := question(career.ID)
		in.ID, in.BusinessID, in.DraftOnly = field, other, draftOnly
		if _, err := service.CreateFormField(ctx, in); !errors.Is(err, application.ErrNotFound) {
			t.Errorf("other business adds (draft only %v) = %v, want ErrNotFound", draftOnly, err)
		}
		if err := service.UpdateFormField(ctx, in); !errors.Is(err, application.ErrNotFound) {
			t.Errorf("other business changes (draft only %v) = %v, want ErrNotFound", draftOnly, err)
		}
		if err := service.DeleteFormField(ctx, other, field, draftOnly); !errors.Is(err, application.ErrNotFound) {
			t.Errorf("other business removes (draft only %v) = %v, want ErrNotFound", draftOnly, err)
		}
	}
}
