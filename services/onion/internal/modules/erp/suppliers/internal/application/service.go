package application

import (
	"context"
	"errors"
	"fmt"
	"math"
	"strings"

	"github.com/voxire/onion/internal/contracts/audit"
	"github.com/voxire/onion/internal/modules/erp/suppliers/internal/domain"
	"github.com/voxire/onion/internal/platform/cache/cacher"
)

type repository interface {
	ListSuppliers(ctx context.Context, businessID int64, limit, offset int) ([]domain.Supplier, bool, error)
	GetSupplierByID(ctx context.Context, businessID, id int64) (domain.Supplier, error)
	CreateSupplier(ctx context.Context, businessID int64, input domain.SupplierInput, events ...audit.Event) (int64, error)
	UpdateSupplier(ctx context.Context, businessID, id int64, input domain.SupplierInput, events ...audit.Event) error
	DeleteSupplier(ctx context.Context, businessID, id int64, events ...audit.Event) error
	SearchActiveByName(ctx context.Context, businessID int64, query string, limit, offset int) ([]domain.SupplierPick, bool, error)
	FindActiveByName(ctx context.Context, businessID int64, name string) (domain.SupplierPick, error)
}

type Service struct {
	repo repository
}

func NewService(_ context.Context, repo repository) *Service {
	return &Service{repo: repo}
}

func paginateSuppliers(page, pageSize int64) (int, int) {
	if page < 1 {
		page = 1
	}
	if pageSize < 1 {
		pageSize = 50
	}
	if pageSize > 500 {
		pageSize = 500
	}
	return int(pageSize), int((page - 1) * pageSize)
}

func (s *Service) ListSuppliers(ctx context.Context, businessID, page, pageSize int64) ([]domain.Supplier, bool, error) {
	limit, offset := paginateSuppliers(page, pageSize)
	items, hasMore, err := s.repo.ListSuppliers(ctx, businessID, limit, offset)
	if err != nil {
		return nil, false, err
	}
	if items == nil {
		items = []domain.Supplier{}
	}
	return items, hasMore, nil
}

func (s *Service) GetSupplierByID(ctx context.Context, businessID, id int64) (domain.Supplier, error) {
	return s.repo.GetSupplierByID(ctx, businessID, id)
}

func (s *Service) CreateSupplier(ctx context.Context, businessID int64, input domain.SupplierInput) (int64, error) {
	id, err := s.repo.CreateSupplier(ctx, businessID, input, audit.Event{
		BusinessID: businessID,
		EntityType: "supplier",
		Action:     "created",
		NewValues:  input,
	})
	if err != nil {
		return 0, err
	}
	s.invalidateCache(ctx, businessID)
	return id, nil
}

func (s *Service) UpdateSupplier(ctx context.Context, businessID, id int64, input domain.SupplierInput) error {
	old, err := s.repo.GetSupplierByID(ctx, businessID, id)
	if err != nil {
		return err
	}
	err = s.repo.UpdateSupplier(ctx, businessID, id, input, audit.Event{
		BusinessID: businessID,
		EntityType: "supplier",
		EntityID:   id,
		Action:     "updated",
		OldValues:  old,
		NewValues:  input,
	})
	if err != nil {
		return err
	}
	s.invalidateCache(ctx, businessID)
	return nil
}

func (s *Service) DeleteSupplier(ctx context.Context, businessID, id int64) error {
	old, err := s.repo.GetSupplierByID(ctx, businessID, id)
	if err != nil {
		return err
	}
	if err := s.repo.DeleteSupplier(ctx, businessID, id, audit.Event{
		BusinessID: businessID,
		EntityType: "supplier",
		EntityID:   id,
		Action:     "deleted",
		OldValues:  old,
	}); err != nil {
		return err
	}
	s.invalidateCache(ctx, businessID)
	return nil
}

func (s *Service) invalidateCache(ctx context.Context, businessID int64) {
	cacher.InvalidateScope(ctx, fmt.Sprintf("*suppliers:%d*", businessID))
}

// registerPageSize caps one page of the Register's supplier picker.
const registerPageSize = 100

// SearchForRegister lists active suppliers whose name contains query, a page
// at a time, for the POS Register.
func (s *Service) SearchForRegister(ctx context.Context, businessID int64, query string, page, pageSize int64) ([]domain.SupplierPick, bool, error) {
	if page < 1 {
		page = 1
	}
	if pageSize < 1 || pageSize > registerPageSize {
		pageSize = registerPageSize
	}
	// Keep the offset inside int32, which is what the query takes.
	if maxPage := math.MaxInt32 / pageSize; page > maxPage {
		page = maxPage
	}
	return s.repo.SearchActiveByName(ctx, businessID, strings.TrimSpace(query), int(pageSize), int((page-1)*pageSize))
}

// FindOrCreateForRegister returns the active supplier with this name, or adds
// one with only a name and phone for the manager to complete later. created
// reports which happened. A retry, which the till sends only after the first
// request finished, finds the supplier the first one added. Two requests at
// the same moment can still both add one: erp_suppliers has no unique name,
// because Operations allows two suppliers with the same name.
func (s *Service) FindOrCreateForRegister(ctx context.Context, businessID int64, name, phone string) (domain.SupplierPick, bool, error) {
	input := domain.SupplierInput{Name: strings.TrimSpace(name), Phone: strings.TrimSpace(phone), IsActive: true}
	if err := input.Validate(); err != nil {
		return domain.SupplierPick{}, false, err
	}
	existing, err := s.repo.FindActiveByName(ctx, businessID, input.Name)
	if err == nil {
		return existing, false, nil
	}
	if !errors.Is(err, domain.ErrSupplierNotFound) {
		return domain.SupplierPick{}, false, err
	}
	id, err := s.CreateSupplier(ctx, businessID, input)
	if err != nil {
		return domain.SupplierPick{}, false, err
	}
	return domain.SupplierPick{ID: id, Name: input.Name, Phone: input.Phone}, true, nil
}
