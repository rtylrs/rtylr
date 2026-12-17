package api

import (
	"bytes"
	"context"
	"database/sql"
	"encoding/json"
	"fmt"
	"io"
	"net/http"
	"net/http/httptest"
	"slices"
	"testing"

	"github.com/voxire/onion/internal/modules/recruit/careers/internal/domain"
	authpkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/cache/cacher"
	serverHttp "github.com/voxire/onion/internal/platform/server/http"
	"github.com/voxire/onion/internal/testutil"
)

const (
	liveTestBusinessID      int64 = 993811
	liveTestOwnerID         int64 = 993812
	liveTestColleagueID     int64 = 993813
	liveTestOtherBusinessID int64 = 993821
	liveTestOtherOwnerID    int64 = 993822

	liveTestBrand      = "live-test-coffee"
	liveTestOtherBrand = "live-test-bakery"
)

type posting struct {
	businessID, ownerID int64
	slug                string
	active, published   bool
	daysOld             int
}

// publicSite serves the module's own routes to an anonymous visitor.
type publicSite struct {
	t        *testing.T
	db       *sql.DB
	router   *serverHttp.LegacyRoutes
	uploader *fakeResumeUploader
}

func newPublicSite(t *testing.T) *publicSite {
	t.Helper()
	db := testutil.OpenDB(t)
	ctx := context.Background()
	if err := cacher.InitializeLocalCache(ctx); err != nil {
		t.Fatalf("InitializeLocalCache: %v", err)
	}
	service := newCareersTestService(db)
	clean := func() {
		for _, table := range []string{"careers_submissions", "careers", "careers_customizations"} {
			// #nosec G202 -- fixed table names.
			if _, err := db.ExecContext(ctx, "DELETE FROM "+table+" WHERE business_id IN (?, ?)", liveTestBusinessID, liveTestOtherBusinessID); err != nil {
				t.Errorf("clean %s: %v", table, err)
			}
		}
	}
	clean()
	t.Cleanup(clean)
	for _, brand := range []domain.CustomizationInput{
		{OwnerID: liveTestOwnerID, BusinessID: liveTestBusinessID, Slug: liveTestBrand, BrandName: "Live Test Coffee"},
		{OwnerID: liveTestOtherOwnerID, BusinessID: liveTestOtherBusinessID, Slug: liveTestOtherBrand, BrandName: "Live Test Bakery"},
	} {
		if err := service.UpsertCustomization(ctx, brand); err != nil {
			t.Fatalf("UpsertCustomization: %v", err)
		}
	}

	uploader := &fakeResumeUploader{}
	previous := defaultResumeUploader
	defaultResumeUploader = func() (resumeObjectUploader, error) { return uploader, nil }
	t.Cleanup(func() { defaultResumeUploader = previous })

	router := serverHttp.NewLegacyRoutes()
	RegisterRoutes(ctx, router, service)
	return &publicSite{t: t, db: db, router: router, uploader: uploader}
}

func (s *publicSite) add(p posting) int64 {
	s.t.Helper()
	result, err := s.db.ExecContext(context.Background(),
		`INSERT INTO careers (business_id, owner_id, slug, title, details, is_active, is_published, created_at)
		 VALUES (?, ?, ?, 'Barista', 'Dial in espresso.', ?, ?, NOW() - INTERVAL ? DAY)`,
		p.businessID, p.ownerID, p.slug, p.active, p.published, p.daysOld)
	if err != nil {
		s.t.Fatalf("insert posting: %v", err)
	}
	id, err := result.LastInsertId()
	if err != nil {
		s.t.Fatalf("posting id: %v", err)
	}
	return id
}

func (s *publicSite) send(method, path string, body, into any) int {
	s.t.Helper()
	var payload io.Reader = http.NoBody
	if body != nil {
		encoded, err := json.Marshal(body)
		if err != nil {
			s.t.Fatalf("encode body: %v", err)
		}
		payload = bytes.NewReader(encoded)
	}
	req := httptest.NewRequest(method, path, payload)
	req.Header.Set("Content-Type", "application/json")
	return s.do(req, into)
}

func (s *publicSite) do(req *http.Request, into any) int {
	s.t.Helper()
	rec := httptest.NewRecorder()
	s.router.ServeHTTP(rec, req)
	if rec.Code == http.StatusOK && into != nil {
		if err := json.Unmarshal(rec.Body.Bytes(), into); err != nil {
			s.t.Fatalf("decode %s: %v: %s", req.URL.Path, err, rec.Body.String())
		}
	}
	return rec.Code
}

func (s *publicSite) page(brand, slug string) (status int, id int64) {
	var page GetPublicCareerResponse
	status = s.send(http.MethodGet, "/recruit/public/career?slug="+brand+"&career_slug="+slug, nil, &page)
	if page.Career != nil {
		id = page.Career.ID
	}
	return status, id
}

func (s *publicSite) apply(brand, slug, resume string) (status int, careerID int64) {
	var answer SubmitApplicationResponse
	status = s.send(http.MethodPost, "/recruit/public/apply", SubmitApplicationRequest{
		Slug: brand, CareerSlug: slug, CandidateName: "Maya Test", Email: "maya@example.test", ResumeURL: resume,
	}, &answer)
	if status == http.StatusOK {
		if err := s.db.QueryRowContext(context.Background(),
			`SELECT career_id FROM careers_submissions WHERE id = ?`, answer.ID).Scan(&careerID); err != nil {
			s.t.Fatalf("read application: %v", err)
		}
	}
	return status, careerID
}

func (s *publicSite) upload(brand, slug string) (status int, key string) {
	s.t.Helper()
	var answer ResumeUploadResponse
	req := buildResumeUploadRequest(s.t, brand, slug, "cv.pdf", "application/pdf", []byte("%PDF-1.4 test"))
	status = s.do(req, &answer)
	return status, answer.Key
}

func (s *publicSite) uploadURL(brand, slug string) int {
	return s.send(http.MethodPost, "/recruit/public/resume-upload-url", ResumeUploadURLRequest{
		Slug: brand, CareerSlug: slug, FileName: "cv.pdf", ContentType: "application/pdf",
	}, nil)
}

func (s *publicSite) assertReaches(brand, slug string, ownerID, want int64) {
	s.t.Helper()
	if status, id := s.page(brand, slug); status != http.StatusOK || id != want {
		s.t.Errorf("page = %d, posting %d; want 200, posting %d", status, id, want)
	}
	if status, id := s.apply(brand, slug, ""); status != http.StatusOK || id != want {
		s.t.Errorf("apply = %d, posting %d; want 200, posting %d", status, id, want)
	}
	prefix := fmt.Sprintf("resumes/%d/%d/", ownerID, want)
	if status, key := s.upload(brand, slug); status != http.StatusOK || !bytes.HasPrefix([]byte(key), []byte(prefix)) {
		s.t.Errorf("upload = %d, key %q; want 200 under %q", status, key, prefix)
	}
	// File storage is not set up in tests, so only the lookup is checked here.
	if status := s.uploadURL(brand, slug); status == http.StatusNotFound {
		s.t.Error("upload URL = 404, want the posting to be found")
	}
}

func (s *publicSite) assertNotFound(brand, slug, resume string) {
	s.t.Helper()
	uploads := s.uploader.calls
	if status, _ := s.page(brand, slug); status != http.StatusNotFound {
		s.t.Errorf("page = %d, want 404", status)
	}
	if status, _ := s.apply(brand, slug, resume); status != http.StatusNotFound {
		s.t.Errorf("apply = %d, want 404", status)
	}
	if status, _ := s.upload(brand, slug); status != http.StatusNotFound {
		s.t.Errorf("upload = %d, want 404", status)
	}
	if status := s.uploadURL(brand, slug); status != http.StatusNotFound {
		s.t.Errorf("upload URL = %d, want 404", status)
	}
	if s.uploader.calls != uploads {
		s.t.Error("a file was stored")
	}
}

func TestPublicCareersListsHoldLivePostings(t *testing.T) {
	site := newPublicSite(t)
	live := site.add(posting{liveTestBusinessID, liveTestOwnerID, "live", true, true, 0})
	draft := site.add(posting{liveTestBusinessID, liveTestOwnerID, "draft", true, false, 0})
	archived := site.add(posting{liveTestBusinessID, liveTestOwnerID, "archived", false, true, 0})
	otherLive := site.add(posting{liveTestOtherBusinessID, liveTestOtherOwnerID, "live", true, true, 0})
	otherDraft := site.add(posting{liveTestOtherBusinessID, liveTestOtherOwnerID, "draft", true, false, 0})

	var all GetActiveCareersResponse
	if status := site.send(http.MethodGet, "/careers", nil, &all); status != http.StatusOK {
		t.Fatalf("GET /careers = %d", status)
	}
	var ids []int64
	for _, career := range all.Careers {
		ids = append(ids, career.ID)
	}
	for _, want := range []int64{live, otherLive} {
		if !slices.Contains(ids, want) {
			t.Errorf("GET /careers misses live posting %d", want)
		}
	}
	for _, unwanted := range []int64{draft, archived, otherDraft} {
		if slices.Contains(ids, unwanted) {
			t.Errorf("GET /careers holds posting %d, which is not live", unwanted)
		}
	}

	var own ListPublicCareersResponse
	if status := site.send(http.MethodGet, "/recruit/public/careers?slug="+liveTestBrand, nil, &own); status != http.StatusOK {
		t.Fatalf("GET /recruit/public/careers = %d", status)
	}
	if len(own.Careers) != 1 || own.Careers[0].ID != live {
		t.Errorf("the business's own list = %+v, want only posting %d", own.Careers, live)
	}
}

func TestPublicPostingIsTheLiveOneOfItsBusiness(t *testing.T) {
	for _, tc := range []struct {
		name              string
		liveAge, draftAge int
		liveFirst         bool
	}{
		{name: "older draft", liveAge: 1, draftAge: 9},
		{name: "newer draft", liveAge: 9, draftAge: 1, liveFirst: true},
	} {
		// Either person may hold the live posting.
		for _, liveOwner := range []int64{liveTestOwnerID, liveTestColleagueID} {
			t.Run(fmt.Sprintf("%s, live one of %d", tc.name, liveOwner), func(t *testing.T) {
				site := newPublicSite(t)
				draftOwner := liveTestOwnerID + liveTestColleagueID - liveOwner
				live := posting{liveTestBusinessID, liveOwner, "barista", true, true, tc.liveAge}
				draft := posting{liveTestBusinessID, draftOwner, "barista", true, false, tc.draftAge}
				var want int64
				if tc.liveFirst {
					want = site.add(live)
					site.add(draft)
				} else {
					site.add(draft)
					want = site.add(live)
				}
				other := site.add(posting{liveTestOtherBusinessID, liveTestOtherOwnerID, "barista", true, true, 0})

				site.assertReaches(liveTestBrand, "barista", liveTestOwnerID, want)
				site.assertReaches(liveTestOtherBrand, "barista", liveTestOtherOwnerID, other)
			})
		}
	}
}

func TestPublicPostingIsNotFoundWhenNotLive(t *testing.T) {
	for _, tc := range []struct {
		name              string
		active, published bool
	}{
		{name: "draft", active: true},
		{name: "archived", published: true},
		{name: "archived draft"},
	} {
		t.Run(tc.name, func(t *testing.T) {
			site := newPublicSite(t)
			site.add(posting{liveTestBusinessID, liveTestOwnerID, "barista", tc.active, tc.published, 0})
			// A live posting of another business does not stand in for it.
			site.add(posting{liveTestOtherBusinessID, liveTestOtherOwnerID, "barista", true, true, 0})
			site.assertNotFound(liveTestBrand, "barista", "")
		})
	}
}

func TestPublicPostingIsNotFoundOnceTakenOffline(t *testing.T) {
	site := newPublicSite(t)
	id := site.add(posting{liveTestBusinessID, liveTestOwnerID, "barista", true, true, 0})
	status, key := site.upload(liveTestBrand, "barista")
	if status != http.StatusOK {
		t.Fatalf("upload = %d, want 200", status)
	}

	if err := newCareersTestService(site.db).DeleteCareer(context.Background(), liveTestBusinessID, id); err != nil {
		t.Fatalf("DeleteCareer: %v", err)
	}
	site.assertNotFound(liveTestBrand, "barista", key)
}

func TestPublicCareersListFollowsPublishing(t *testing.T) {
	site := newPublicSite(t)
	id := site.add(posting{testutil.BusinessID, testutil.OwnerID, "follows-publishing", true, false, 0})
	t.Cleanup(func() {
		if _, err := site.db.ExecContext(context.Background(), `DELETE FROM careers WHERE id = ?`, id); err != nil {
			t.Errorf("clean posting: %v", err)
		}
	})
	owner := &authpkg.AuthUser{
		UserID: testutil.OwnerID, BusinessID: testutil.BusinessID,
		EffectiveAccess: &authorization.EffectiveAccess{
			BusinessID: testutil.BusinessID, IsOwner: true,
			Apps: []authorization.EffectiveAppAccess{{AppID: authorization.AppRecruit, Licensed: true, HasAccess: true}},
		},
	}
	listed := func() bool {
		var all GetActiveCareersResponse
		if status := site.send(http.MethodGet, "/careers", nil, &all); status != http.StatusOK {
			t.Fatalf("GET /careers = %d", status)
		}
		return slices.ContainsFunc(all.Careers, func(career *Career) bool { return career.ID == id })
	}
	asOwner := func(method string, body any) {
		encoded, err := json.Marshal(body)
		if err != nil {
			t.Fatalf("encode body: %v", err)
		}
		req := httptest.NewRequest(method, "/recruit/careers", bytes.NewReader(encoded))
		req.Header.Set("Content-Type", "application/json")
		if status := site.do(req.WithContext(authpkg.WithAuthUser(req.Context(), owner)), nil); status != http.StatusOK {
			t.Fatalf("%s /recruit/careers = %d", method, status)
		}
	}
	publish := func(published bool) {
		asOwner(http.MethodPut, UpdateRecruitCareerRequest{
			ID: id, Slug: "follows-publishing", Title: "Barista", Details: "Dial in espresso.", IsPublished: published,
		})
	}

	if listed() {
		t.Fatal("a draft is listed")
	}
	publish(true)
	if !listed() {
		t.Error("not listed after publishing")
	}
	publish(false)
	if listed() {
		t.Error("still listed after unpublishing")
	}
	publish(true)
	if !listed() {
		t.Error("not listed after publishing again")
	}
	asOwner(http.MethodDelete, DeleteRecruitCareerRequest{ID: id})
	if listed() {
		t.Error("still listed after archiving")
	}
}
