package api

import (
	"testing"

	hrcore "github.com/voxire/onion/internal/modules/hr/hr_core"
)

func TestToConfigPayloadDefaultsTimeTrackingModel(t *testing.T) {
	payload := withPayrollConfig(toConfigPayload(nil, &hrcore.Config{}), "", false)
	if payload.TimeTrackingModel != "both" {
		t.Fatalf("time_tracking_model = %q, want both", payload.TimeTrackingModel)
	}
	if payload.PayrollConfigured || payload.PayrollEnabled || payload.PayrollPeriod != "" {
		t.Fatalf("expected unconfigured payroll flags, got %+v", payload)
	}
}

func TestWithPayrollConfigIncludesPayrollFieldsWhenConfigured(t *testing.T) {
	payload := withPayrollConfig(toConfigPayload(nil, &hrcore.Config{}), "monthly", true)
	if !payload.PayrollEnabled || !payload.PayrollConfigured || payload.PayrollPeriod != "monthly" {
		t.Fatalf("expected configured monthly payroll flags, got %+v", payload)
	}
}
