use std::sync::Arc;

use async_trait::async_trait;
use chrono::{Datelike, Duration, Utc};
use onion_platform::auth::AuthUser;
use onion_platform::authorization::APP_HR;
use onion_platform::tenant::TenantResolver;

use crate::domain::{
    describe_conflict, governing_entries, monday_first_weekday, normalize_break_type,
    parse_date_strict, parse_window, trim_hhmm, validate_availability, validate_shift,
    window_contains, windows_overlap, AvailabilityRecord, BreakRecord, ConflictInfo,
    ListAvailabilityParams, ListBreaksParams, ListShiftsParams, MyScheduleShift, RosterParams,
    ShiftAssignmentRecord, ShiftError, ShiftRecord, StartBreakInput, DEFAULT_SHIFT_COLOR,
    DEFAULT_SHIFT_STATUS, PERMISSION_MANAGE_SCHEDULES,
};

#[async_trait]
pub trait ShiftRepository: Send + Sync {
    async fn list_shifts(
        &self,
        business_id: i64,
        params: &ListShiftsParams,
    ) -> Result<(Vec<ShiftRecord>, i64), ShiftError>;
    async fn get_shift(&self, business_id: i64, id: i64) -> Result<ShiftRecord, ShiftError>;
    async fn create_shift(
        &self,
        business_id: i64,
        record: &ShiftRecord,
    ) -> Result<ShiftRecord, ShiftError>;
    async fn update_shift(&self, business_id: i64, record: &ShiftRecord) -> Result<(), ShiftError>;
    async fn delete_shift(&self, business_id: i64, id: i64) -> Result<(), ShiftError>;
    async fn list_roster_assignments(
        &self,
        business_id: i64,
        week_start: &str,
        week_end: &str,
    ) -> Result<Vec<ShiftAssignmentRecord>, ShiftError>;
    async fn create_shift_assignment(
        &self,
        business_id: i64,
        assignment: &ShiftAssignmentRecord,
    ) -> Result<ShiftAssignmentRecord, ShiftError>;
    async fn publish_roster_assignments(
        &self,
        business_id: i64,
        week_start: &str,
        week_end: &str,
    ) -> Result<(), ShiftError>;
    async fn list_employee_assignments_for_date(
        &self,
        business_id: i64,
        employee_id: i64,
        date: &str,
    ) -> Result<Vec<ShiftAssignmentRecord>, ShiftError>;
    async fn list_staff_shifts_in_range(
        &self,
        business_id: i64,
        staff_id: i64,
        week_start: &str,
        week_end: &str,
    ) -> Result<Vec<ShiftRecord>, ShiftError>;
    async fn list_published_employee_assignments_in_range(
        &self,
        business_id: i64,
        employee_id: i64,
        week_start: &str,
        week_end: &str,
    ) -> Result<Vec<MyScheduleShift>, ShiftError>;

    async fn list_availability(
        &self,
        business_id: i64,
        params: &ListAvailabilityParams,
    ) -> Result<(Vec<AvailabilityRecord>, i64), ShiftError>;
    async fn get_availability(
        &self,
        business_id: i64,
        id: i64,
    ) -> Result<AvailabilityRecord, ShiftError>;
    async fn upsert_availability(
        &self,
        business_id: i64,
        entry: &AvailabilityRecord,
    ) -> Result<AvailabilityRecord, ShiftError>;
    async fn delete_availability(&self, business_id: i64, id: i64) -> Result<(), ShiftError>;
    async fn list_availability_for_staff_date(
        &self,
        business_id: i64,
        staff_id: i64,
        date: &str,
        day_of_week: i32,
    ) -> Result<Vec<AvailabilityRecord>, ShiftError>;

    async fn list_breaks(
        &self,
        business_id: i64,
        params: &ListBreaksParams,
    ) -> Result<Vec<BreakRecord>, ShiftError>;
    async fn get_break(&self, business_id: i64, id: i64) -> Result<BreakRecord, ShiftError>;
    async fn get_open_break_by_employee(
        &self,
        business_id: i64,
        employee_id: i64,
    ) -> Result<Option<BreakRecord>, ShiftError>;
    async fn get_open_break_by_staff(
        &self,
        business_id: i64,
        staff_id: i64,
    ) -> Result<Option<BreakRecord>, ShiftError>;
    async fn create_break(
        &self,
        business_id: i64,
        input: &StartBreakInput,
    ) -> Result<BreakRecord, ShiftError>;
    async fn end_break(&self, business_id: i64, id: i64) -> Result<BreakRecord, ShiftError>;

    async fn staff_id_by_user_id(&self, business_id: i64, user_id: i64) -> Result<i64, ShiftError>;
    async fn staff_id_by_employee_id(
        &self,
        business_id: i64,
        employee_id: i64,
    ) -> Result<i64, ShiftError>;
    async fn employee_id_by_user_id(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<i64, ShiftError>;
    async fn has_permission(
        &self,
        business_id: i64,
        employee_id: i64,
        permission_key: &str,
    ) -> Result<bool, ShiftError>;
    async fn employee_display_name(
        &self,
        business_id: i64,
        employee_id: i64,
    ) -> Result<String, ShiftError>;
    async fn has_approved_leave(
        &self,
        business_id: i64,
        employee_id: i64,
        date: &str,
    ) -> Result<bool, ShiftError>;
}

pub struct ShiftService {
    repository: Arc<dyn ShiftRepository>,
    tenant: Arc<dyn TenantResolver>,
    leave_checks_enabled: bool,
}

impl ShiftService {
    pub fn new(repository: Arc<dyn ShiftRepository>, tenant: Arc<dyn TenantResolver>) -> Self {
        Self {
            repository,
            tenant,
            leave_checks_enabled: false,
        }
    }

    pub fn with_leave_checks(mut self, enabled: bool) -> Self {
        self.leave_checks_enabled = enabled;
        self
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list_shifts(
        &self,
        business_id: i64,
        mut params: ListShiftsParams,
    ) -> Result<(Vec<ShiftRecord>, i64), ShiftError> {
        if params.limit <= 0 {
            params.limit = 20;
        }
        if params.limit > 100 {
            params.limit = 100;
        }
        self.repository.list_shifts(business_id, &params).await
    }

    pub async fn create_shift(
        &self,
        business_id: i64,
        mut shift: ShiftRecord,
    ) -> Result<ShiftRecord, ShiftError> {
        if shift.color.is_empty() {
            shift.color = DEFAULT_SHIFT_COLOR.to_string();
        }
        if shift.status.is_empty() {
            shift.status = DEFAULT_SHIFT_STATUS.to_string();
        }
        validate_shift(&shift)?;
        self.repository.create_shift(business_id, &shift).await
    }

    pub async fn update_shift(
        &self,
        business_id: i64,
        patch: ShiftRecord,
    ) -> Result<ShiftRecord, ShiftError> {
        let existing = self.repository.get_shift(business_id, patch.id).await?;
        let mut merged = existing.clone();
        if patch.location_id != 0 {
            merged.location_id = patch.location_id;
        }
        if !patch.name.is_empty() {
            merged.name = patch.name;
        }
        if !patch.start_time.is_empty() {
            merged.start_time = patch.start_time;
        }
        if !patch.end_time.is_empty() {
            merged.end_time = patch.end_time;
        }
        if !patch.color.is_empty() {
            merged.color = patch.color;
        }
        if patch.department_id != 0 {
            merged.department_id = patch.department_id;
        }
        if !patch.date.is_empty() {
            merged.date = patch.date;
        }
        if patch.break_duration_minutes != 0 {
            merged.break_duration_minutes = patch.break_duration_minutes;
        }
        if !patch.status.is_empty() {
            merged.status = patch.status;
        }
        if !patch.notes.is_empty() {
            merged.notes = patch.notes;
        }
        validate_shift(&merged)?;
        self.repository.update_shift(business_id, &merged).await?;
        self.repository.get_shift(business_id, patch.id).await
    }

    pub async fn delete_shift(&self, business_id: i64, shift_id: i64) -> Result<(), ShiftError> {
        self.repository.delete_shift(business_id, shift_id).await
    }

    pub async fn get_roster(
        &self,
        business_id: i64,
        params: RosterParams,
    ) -> Result<(Vec<ShiftAssignmentRecord>, Vec<ConflictInfo>), ShiftError> {
        let week_start =
            parse_date_strict(&params.week_start).ok_or(ShiftError::InvalidScheduleDate)?;
        let week_end = week_start + Duration::days(7);
        if week_start.year() < 1000 || week_end.year() > 9999 {
            return Err(ShiftError::InvalidScheduleDate);
        }
        let week_end_text = week_end.format("%Y-%m-%d").to_string();
        let assignments = self
            .repository
            .list_roster_assignments(business_id, &params.week_start, &week_end_text)
            .await?;
        let mut conflicts = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for assignment in &assignments {
            let key = format!("{}-{}", assignment.date, assignment.employee_id);
            if self.leave_checks_enabled {
                if let Ok(true) = self
                    .repository
                    .has_approved_leave(business_id, assignment.employee_id, &assignment.date)
                    .await
                {
                    conflicts.push(ConflictInfo {
                        employee_id: assignment.employee_id,
                        date: assignment.date.clone(),
                        conflict_type: "leave".to_string(),
                        description: "Employee has approved leave on this date".to_string(),
                    });
                }
            }
            if !seen.insert(key) {
                conflicts.push(ConflictInfo {
                    employee_id: assignment.employee_id,
                    date: assignment.date.clone(),
                    conflict_type: "double_shift".to_string(),
                    description: "Employee is assigned to multiple shifts on this date".to_string(),
                });
            }
        }
        Ok((assignments, conflicts))
    }

    pub async fn create_shift_assignment(
        &self,
        business_id: i64,
        assignment: ShiftAssignmentRecord,
    ) -> Result<(ShiftAssignmentRecord, Vec<String>), ShiftError> {
        let shift = self
            .repository
            .get_shift(business_id, assignment.shift_id)
            .await?;
        let conflicts = self
            .detect_conflicts(business_id, assignment.employee_id, &assignment.date)
            .await;
        if conflicts.iter().any(|conflict| {
            conflict.conflict_type == "leave" || conflict.conflict_type == "existing_shift"
        }) {
            return Err(ShiftError::RosterConflict);
        }
        let availability_conflicts = self
            .detect_availability_conflicts(
                business_id,
                assignment.employee_id,
                &assignment.date,
                &shift.start_time,
                &shift.end_time,
            )
            .await;
        let created = self
            .repository
            .create_shift_assignment(business_id, &assignment)
            .await?;
        let warnings = availability_conflicts
            .iter()
            .map(describe_conflict)
            .collect();
        Ok((created, warnings))
    }

    pub async fn publish_roster(
        &self,
        business_id: i64,
        _location_id: i64,
        week_start: &str,
    ) -> Result<(), ShiftError> {
        let ws = parse_date_strict(week_start)
            .ok_or_else(|| ShiftError::Other("invalid week_start".to_string()))?;
        let week_end = (ws + Duration::days(7)).format("%Y-%m-%d").to_string();
        self.repository
            .publish_roster_assignments(business_id, week_start, &week_end)
            .await
    }

    async fn detect_conflicts(
        &self,
        business_id: i64,
        employee_id: i64,
        date: &str,
    ) -> Vec<ConflictInfo> {
        let mut conflicts = Vec::new();
        if self.leave_checks_enabled {
            if let Ok(true) = self
                .repository
                .has_approved_leave(business_id, employee_id, date)
                .await
            {
                conflicts.push(ConflictInfo {
                    employee_id,
                    date: date.to_string(),
                    conflict_type: "leave".to_string(),
                    description: "Employee has approved leave on this date".to_string(),
                });
            }
        }
        if let Ok(existing) = self
            .repository
            .list_employee_assignments_for_date(business_id, employee_id, date)
            .await
        {
            if !existing.is_empty() {
                conflicts.push(ConflictInfo {
                    employee_id,
                    date: date.to_string(),
                    conflict_type: "existing_shift".to_string(),
                    description: "Employee already has a shift assignment on this date".to_string(),
                });
            }
        }
        conflicts
    }

    async fn caller_staff_id(&self, business_id: i64, user_id: i64) -> Result<i64, ShiftError> {
        self.repository
            .staff_id_by_user_id(business_id, user_id)
            .await
    }

    async fn caller_has_manage_schedules(
        &self,
        auth_user: &AuthUser,
        business_id: i64,
        user_id: i64,
    ) -> Result<bool, ShiftError> {
        if auth_user.has_any_app_scope(APP_HR)
            && auth_user.has_app_permission(APP_HR, "hr:schedules:manage")
        {
            return Ok(true);
        }
        let employee_id = match self
            .repository
            .employee_id_by_user_id(business_id, user_id)
            .await
        {
            Ok(id) if id > 0 => id,
            _ => return Ok(false),
        };
        self.repository
            .has_permission(business_id, employee_id, PERMISSION_MANAGE_SCHEDULES)
            .await
    }

    pub async fn list_availability(
        &self,
        auth_user: &AuthUser,
        business_id: i64,
        caller_user_id: i64,
        mut params: ListAvailabilityParams,
    ) -> Result<(Vec<AvailabilityRecord>, i64), ShiftError> {
        let caller_staff_id = match self.caller_staff_id(business_id, caller_user_id).await {
            Ok(id) => id,
            Err(ShiftError::StaffNotLinked) => 0,
            Err(error) => return Err(error),
        };
        if params.staff_id == 0 || params.staff_id != caller_staff_id {
            let allowed = self
                .caller_has_manage_schedules(auth_user, business_id, caller_user_id)
                .await?;
            if !allowed {
                if params.staff_id != 0 && params.staff_id != caller_staff_id {
                    return Err(ShiftError::PermissionDenied);
                }
                if caller_staff_id == 0 {
                    return Err(ShiftError::StaffNotLinked);
                }
                params.staff_id = caller_staff_id;
            }
        }
        if params.limit <= 0 {
            params.limit = 20;
        }
        if params.limit > 100 {
            params.limit = 100;
        }
        if params.offset < 0 {
            params.offset = 0;
        }
        self.repository
            .list_availability(business_id, &params)
            .await
    }

    pub async fn set_availability(
        &self,
        auth_user: &AuthUser,
        business_id: i64,
        caller_user_id: i64,
        entry: AvailabilityRecord,
    ) -> Result<AvailabilityRecord, ShiftError> {
        validate_availability(&entry)?;
        self.authorize_availability_write(auth_user, business_id, caller_user_id, entry.staff_id)
            .await?;
        self.repository
            .upsert_availability(business_id, &entry)
            .await
    }

    pub async fn delete_availability(
        &self,
        auth_user: &AuthUser,
        business_id: i64,
        caller_user_id: i64,
        id: i64,
    ) -> Result<(), ShiftError> {
        let existing = self.repository.get_availability(business_id, id).await?;
        self.authorize_availability_write(
            auth_user,
            business_id,
            caller_user_id,
            existing.staff_id,
        )
        .await?;
        self.repository.delete_availability(business_id, id).await
    }

    async fn authorize_availability_write(
        &self,
        auth_user: &AuthUser,
        business_id: i64,
        caller_user_id: i64,
        target_staff_id: i64,
    ) -> Result<(), ShiftError> {
        let caller_staff_id = match self.caller_staff_id(business_id, caller_user_id).await {
            Ok(id) => id,
            Err(ShiftError::StaffNotLinked) => 0,
            Err(error) => return Err(error),
        };
        if caller_staff_id != 0 && caller_staff_id == target_staff_id {
            return Ok(());
        }
        if self
            .caller_has_manage_schedules(auth_user, business_id, caller_user_id)
            .await?
        {
            Ok(())
        } else {
            Err(ShiftError::PermissionDenied)
        }
    }

    async fn detect_availability_conflicts(
        &self,
        business_id: i64,
        employee_id: i64,
        date: &str,
        shift_start: &str,
        shift_end: &str,
    ) -> Vec<ConflictInfo> {
        let staff_id = match self
            .repository
            .staff_id_by_employee_id(business_id, employee_id)
            .await
        {
            Ok(id) => id,
            Err(_) => return Vec::new(),
        };
        let day = match parse_date_strict(date) {
            Some(value) => value,
            None => return Vec::new(),
        };
        let entries = match self
            .repository
            .list_availability_for_staff_date(
                business_id,
                staff_id,
                date,
                monday_first_weekday(day),
            )
            .await
        {
            Ok(entries) => entries,
            Err(_) => return Vec::new(),
        };
        if entries.is_empty() {
            return Vec::new();
        }
        let governing = governing_entries(&entries);
        let shift_window = match parse_window(shift_start, shift_end) {
            Some(window) => window,
            None => return Vec::new(),
        };
        let mut blocked = Vec::new();
        let mut offered = Vec::new();
        for entry in governing {
            if entry.is_available {
                offered.push(entry);
            } else {
                blocked.push(entry);
            }
        }
        for blocked_entry in &blocked {
            if let Some(window) = parse_window(&blocked_entry.start_time, &blocked_entry.end_time) {
                if windows_overlap(&shift_window, &window) {
                    return vec![ConflictInfo {
                        employee_id,
                        date: date.to_string(),
                        conflict_type: "availability".to_string(),
                        description: format!(
                            "Staff member is marked unavailable {}-{} on {}",
                            blocked_entry.start_time, blocked_entry.end_time, date
                        ),
                    }];
                }
            }
        }
        if offered.is_empty() {
            return Vec::new();
        }
        for offered_entry in &offered {
            if let Some(window) = parse_window(&offered_entry.start_time, &offered_entry.end_time) {
                if window_contains(&window, &shift_window) {
                    return Vec::new();
                }
            }
        }
        vec![ConflictInfo {
            employee_id,
            date: date.to_string(),
            conflict_type: "availability".to_string(),
            description: format!(
                "Shift {}-{} on {} falls outside the staff member's declared availability",
                shift_start, shift_end, date
            ),
        }]
    }

    async fn resolve_caller_employee_id(&self, business_id: i64, user_id: i64) -> i64 {
        if business_id <= 0 || user_id <= 0 {
            return 0;
        }
        match self
            .repository
            .employee_id_by_user_id(business_id, user_id)
            .await
        {
            Ok(id) if id > 0 => id,
            _ => 0,
        }
    }

    async fn resolve_employee_name(&self, business_id: i64, employee_id: i64) -> String {
        if employee_id <= 0 {
            return String::new();
        }
        self.repository
            .employee_display_name(business_id, employee_id)
            .await
            .unwrap_or_default()
            .trim()
            .to_string()
    }

    pub async fn list_breaks(
        &self,
        business_id: i64,
        caller_user_id: i64,
        can_manage: bool,
        mut limit: i32,
        mut offset: i32,
    ) -> Result<Vec<BreakRecord>, ShiftError> {
        if limit <= 0 {
            limit = 100;
        }
        if limit > 200 {
            limit = 200;
        }
        if offset < 0 {
            offset = 0;
        }
        let mut params = ListBreaksParams {
            employee_id: None,
            limit,
            offset,
        };
        if !can_manage {
            let caller_employee_id = self
                .resolve_caller_employee_id(business_id, caller_user_id)
                .await;
            if caller_employee_id <= 0 {
                return Err(ShiftError::PermissionDenied);
            }
            params.employee_id = Some(caller_employee_id);
        }
        self.repository.list_breaks(business_id, &params).await
    }

    pub async fn start_break(
        &self,
        business_id: i64,
        caller_user_id: i64,
        can_manage: bool,
        mut input: StartBreakInput,
    ) -> Result<BreakRecord, ShiftError> {
        input.break_type = normalize_break_type(&input.break_type)?;
        input.staff_name = input.staff_name.trim().to_string();
        let caller_employee_id = self
            .resolve_caller_employee_id(business_id, caller_user_id)
            .await;
        let mut caller_staff_id = if caller_user_id > 0 {
            self.repository
                .staff_id_by_user_id(business_id, caller_user_id)
                .await
                .unwrap_or(0)
        } else {
            0
        };
        if caller_staff_id < 0 {
            caller_staff_id = 0;
        }
        if !can_manage {
            if caller_employee_id <= 0 {
                return Err(ShiftError::PermissionDenied);
            }
            if input.employee_id > 0 && input.employee_id != caller_employee_id {
                return Err(ShiftError::PermissionDenied);
            }
            if input.staff_id > 0 && caller_staff_id > 0 && input.staff_id != caller_staff_id {
                return Err(ShiftError::PermissionDenied);
            }
            input.employee_id = caller_employee_id;
            if caller_staff_id > 0 {
                input.staff_id = caller_staff_id;
            } else {
                input.staff_id = caller_employee_id;
            }
        } else if input.employee_id == 0 && input.staff_id == 0 {
            input.employee_id = caller_employee_id;
            if caller_staff_id > 0 {
                input.staff_id = caller_staff_id;
            } else if caller_employee_id > 0 {
                input.staff_id = caller_employee_id;
            } else {
                input.staff_id = caller_user_id;
            }
        } else if input.employee_id == 0
            && input.staff_id > 0
            && caller_staff_id > 0
            && input.staff_id == caller_staff_id
        {
            input.employee_id = caller_employee_id;
        } else if input.staff_id == 0 && input.employee_id > 0 {
            if let Ok(staff_id) = self
                .repository
                .staff_id_by_employee_id(business_id, input.employee_id)
                .await
            {
                if staff_id > 0 {
                    input.staff_id = staff_id;
                }
            }
            if input.staff_id == 0 {
                input.staff_id = input.employee_id;
            }
        }
        if input.staff_name.is_empty() && input.employee_id > 0 {
            input.staff_name = self
                .resolve_employee_name(business_id, input.employee_id)
                .await;
        }
        if input.staff_name.is_empty() {
            if input.staff_id > 0 {
                input.staff_name = format!("Staff #{}", input.staff_id);
            } else {
                input.staff_name = "Team member".to_string();
            }
        }
        if input.employee_id > 0 {
            if self
                .repository
                .get_open_break_by_employee(business_id, input.employee_id)
                .await?
                .is_some()
            {
                return Err(ShiftError::BreakAlreadyOpen);
            }
        } else if input.staff_id > 0
            && self
                .repository
                .get_open_break_by_staff(business_id, input.staff_id)
                .await?
                .is_some()
        {
            return Err(ShiftError::BreakAlreadyOpen);
        }
        self.repository.create_break(business_id, &input).await
    }

    pub async fn end_break(
        &self,
        business_id: i64,
        caller_user_id: i64,
        break_id: i64,
        can_manage: bool,
    ) -> Result<BreakRecord, ShiftError> {
        if break_id <= 0 {
            return Err(ShiftError::BreakNotFound);
        }
        let existing = self.repository.get_break(business_id, break_id).await?;
        if !can_manage {
            let caller_employee_id = self
                .resolve_caller_employee_id(business_id, caller_user_id)
                .await;
            if caller_employee_id <= 0 || existing.employee_id != caller_employee_id {
                return Err(ShiftError::PermissionDenied);
            }
        }
        if existing.ended_at.is_some() {
            return Err(ShiftError::BreakAlreadyEnded);
        }
        self.repository.end_break(business_id, break_id).await
    }

    async fn resolve_caller_staff_id(
        &self,
        business_id: i64,
        caller_user_id: i64,
        caller_employee_id: i64,
    ) -> Result<i64, ShiftError> {
        if business_id <= 0 {
            return Ok(0);
        }
        if caller_user_id > 0 {
            match self
                .repository
                .staff_id_by_user_id(business_id, caller_user_id)
                .await
            {
                Ok(id) if id > 0 => return Ok(id),
                Ok(_) => {}
                Err(ShiftError::StaffNotLinked) => {}
                Err(error) => return Err(error),
            }
        }
        if caller_employee_id > 0 {
            match self
                .repository
                .staff_id_by_employee_id(business_id, caller_employee_id)
                .await
            {
                Ok(id) if id > 0 => return Ok(id),
                Ok(_) => {}
                Err(ShiftError::StaffNotLinked) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(0)
    }

    pub async fn get_my_schedule(
        &self,
        business_id: i64,
        caller_user_id: i64,
        week_start_str: &str,
    ) -> Result<(String, Vec<MyScheduleShift>), ShiftError> {
        let trimmed = week_start_str.trim();
        let start = if trimmed.is_empty() {
            let today = Utc::now().date_naive();
            today - Duration::days(i64::from(today.weekday().num_days_from_monday()))
        } else {
            parse_date_strict(trimmed).ok_or(ShiftError::InvalidScheduleDate)?
        };
        let week_start = start.format("%Y-%m-%d").to_string();
        let week_end = (start + Duration::days(7)).format("%Y-%m-%d").to_string();
        let caller_employee_id = self
            .resolve_caller_employee_id(business_id, caller_user_id)
            .await;
        let caller_staff_id = self
            .resolve_caller_staff_id(business_id, caller_user_id, caller_employee_id)
            .await?;
        let mut result = Vec::new();
        if caller_staff_id > 0 {
            let shifts = self
                .repository
                .list_staff_shifts_in_range(business_id, caller_staff_id, &week_start, &week_end)
                .await?;
            for shift in shifts {
                if shift.status == "cancelled" {
                    continue;
                }
                result.push(MyScheduleShift {
                    id: shift.id,
                    source: "shift".to_string(),
                    date: shift.date,
                    start_time: trim_hhmm(&shift.start_time),
                    end_time: trim_hhmm(&shift.end_time),
                    status: shift.status,
                    name: shift.name,
                    color: shift.color,
                    notes: shift.notes,
                    published: true,
                });
            }
        }
        if caller_employee_id > 0 {
            let assignments = self
                .repository
                .list_published_employee_assignments_in_range(
                    business_id,
                    caller_employee_id,
                    &week_start,
                    &week_end,
                )
                .await?;
            for mut assignment in assignments {
                if assignment.status == "cancelled" {
                    continue;
                }
                assignment.start_time = trim_hhmm(&assignment.start_time);
                assignment.end_time = trim_hhmm(&assignment.end_time);
                result.push(assignment);
            }
        }
        result.sort_by(|a, b| {
            a.date
                .cmp(&b.date)
                .then_with(|| a.start_time.cmp(&b.start_time))
                .then_with(|| a.id.cmp(&b.id))
        });
        Ok((week_start, result))
    }
}

pub fn conflict_info_to_strings(conflicts: &[ConflictInfo]) -> Vec<String> {
    conflicts.iter().map(describe_conflict).collect()
}
