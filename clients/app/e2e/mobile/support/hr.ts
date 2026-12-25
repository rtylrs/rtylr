import {
  encodeListAttendanceResponse,
  type AttendanceRecordPayload,
} from '@voxire/voxie/hr/attendance/v1/types';
import {
  encodeListBenefitsResponse,
  encodeListMyBenefitEnrollmentsResponse,
  type BenefitEnrollment,
  type BenefitPlan,
} from '@voxire/voxie/hr/benefit/v1/types';
import {
  encodeGetDashboardWidgetsResponse,
  encodeGetHRDashboardResponse,
  type DashboardStats,
} from '@voxire/voxie/hr/dashboard/v1/types';
import {
  encodeListDepartmentsResponse,
  type DepartmentPayload,
} from '@voxire/voxie/hr/department/v1/types';
import {
  encodeEmployeeDocumentPayload,
  type EmployeeDocumentPayload,
} from '@voxire/voxie/hr/document/v1/types';
import {
  encodePayrollRunPayload,
  type PayrollEntryPayload,
  type PayrollRunPayload,
} from '@voxire/voxie/hr/employees/payroll/runs/v1/types';
import {
  encodeListAssetsResponse,
  encodeListEquipmentRequestsResponse,
  type AssetPayload,
  type EquipmentRequestPayload,
} from '@voxire/voxie/hr/equipment/v1/types';
import {
  encodeListLeaveBalancesResponse,
  encodeListLeaveRequestsResponse,
  encodeListLeaveTypesResponse,
  type LeaveBalancePayload,
  type LeaveRequestPayload,
  type LeaveTypePayload,
} from '@voxire/voxie/hr/leave/v1/types';
import {
  encodeListChecklistTemplatesResponse,
  encodeListEmployeeChecklistsResponse,
  type ChecklistTemplatePayload,
  type EmployeeChecklistPayload,
} from '@voxire/voxie/hr/onboarding/v1/types';
import { encodeListOneOnOnesResponse, type OneOnOne } from '@voxire/voxie/hr/one_on_one/v1/types';
import {
  encodeListOvertimeRequestsResponse,
  type OvertimeRequestPayload,
} from '@voxire/voxie/hr/overtime/v1/types';
import { encodeListPayrollResponse, type PayrollRecord } from '@voxire/voxie/hr/payroll/v1/types';
import {
  encodeListGoalsResponse,
  encodeListReviewCyclesResponse,
  encodePerformanceReviewPayload,
  encodeReviewCyclePayload,
  type PerformanceReviewPayload,
  type ReviewCyclePayload,
  type ReviewGoalPayload,
} from '@voxire/voxie/hr/performance/v1/types';
import { encodeListReviewsResponse, type Review } from '@voxire/voxie/hr/review/v1/types';
import {
  encodeListAvailabilityResponse,
  encodeListShiftsResponse,
  encodeShiftAssignmentPayload,
  type AvailabilityPayload,
  type ShiftAssignmentPayload,
  type ShiftPayload,
} from '@voxire/voxie/hr/shift/v1/types';
import {
  encodeGetStaffResponse,
  encodeListStaffResponse,
  encodeStaff,
  type Staff,
} from '@voxire/voxie/hr/staff/v1/types';
import {
  encodeListTimeEntriesResponse,
  encodeListTimesheetsResponse,
  encodeTimesheetPayload,
  type TimeEntryPayload,
  type TimesheetPayload,
} from '@voxire/voxie/hr/time_entry/v1/types';
import {
  encodeListTrainingCoursesResponse,
  type TrainingCourse,
} from '@voxire/voxie/hr/training/v1/types';
import { encodeGetMySubscriptionResponse } from '@voxire/voxie/hub/subscription/v1/types';
import type { BrowserContext, Page, Route } from '../../fixtures';
import { ALL_APP_IDS, PORTAL_URL, stubMobileSession, type MobileLanguage } from './session';

export const HR_URL = `${PORTAL_URL}/hr`;

/** The clock the HR stubs assume: a Wednesday, so the roster week is 9 to 15 March. */
export const HR_NOW = '2026-03-11T10:00:00Z';
/** The Monday of the stubbed week. */
export const HR_WEEK_START = '2026-03-09';

/** Ids are far from list positions on purpose, so a row that shows its index is caught. */
export const HR_STAFF_IDS = ['117', '124', '131', '109', '143', '152', '166', '178', '185', '190'];
/** The long name, and the employee every single-record route opens by default. */
export const HR_STAFF_ID = HR_STAFF_IDS[0];
/** The signed in owner's own employee record. */
export const HR_ME_ID = HR_STAFF_IDS[1];
export const HR_DEPARTMENT_IDS = ['21', '24', '27', '32', '36', '39'];
export const HR_SHIFT_IDS = ['71', '74', '78'];
export const HR_LEAVE_TYPE_IDS = ['51', '54', '57'];
export const HR_TIMESHEET_ID = '812';
export const HR_PAYROLL_RUN_ID = '431';
export const HR_REVIEW_CYCLE_ID = '64';
export const HR_LOCATION_ID = 15;

/** `YYYY-MM-DD`, `offset` days from the stubbed today. */
export function hrDay(offset = 0, now: string | Date = HR_NOW): string {
  const day = new Date(now);
  day.setUTCDate(day.getUTCDate() + offset);
  return day.toISOString().slice(0, 10);
}

const TEXT = {
  en: {
    company: 'Two Shots Coffee',
    people: [
      ['Maria-Christina', 'Abou Ghazaleh-Papadopoulos'],
      ['Omar', 'Haddad'],
      ['نور', 'الصباغ'],
      ['Karim', 'Saab'],
      ['Alexandre-Emmanuel', 'de Villeneuve-Khoury'],
      ['Lina', 'Mansour'],
      ['Rami', 'Nassar'],
      ['Joelle', 'Tannous'],
      ['Hassan', 'Fakih'],
      ['Yara', 'Aoun'],
    ],
    roles: ['Senior regional operations and training manager', 'Barista', 'Cashier', 'Baker'],
    departments: [
      'Operations and customer experience',
      'Kitchen',
      'Finance',
      'People',
      'Marketing',
      'Delivery',
    ],
    shifts: ['Opening', 'Midday', 'Closing'],
    leaveTypes: ['Annual leave', 'Sick leave', 'Unpaid leave'],
    leaveNotes: ['Family wedding in Tripoli', 'Medical appointment', 'Travel'],
    location: 'Hamra branch',
    timeEntry: 'Stock count and supplier handover',
    overtime: 'Covered the evening event',
    review: 'Leads the opening team well and trains new baristas.',
    period: 'Q1 2026',
    cycle: 'First half 2026 performance review',
    goals: ['Train two new shift leads', 'Cut milk waste by ten percent'],
    goalNote: 'Measured every month against the stock report.',
    oneOnOne: 'Talked about the summer schedule.',
    topics: ['Summer schedule', 'Barista training'],
    template: 'New barista onboarding',
    templateItems: ['Sign the contract', 'Food safety course', 'Meet the team'],
    offboarding: ['Return the keys and the uniform', 'Hand over the supplier contacts'],
    courses: ['Food safety and allergen handling for front of house teams', 'Latte art basics'],
    benefits: ['Family health insurance', 'Transport allowance'],
    provider: 'Cedars Insurance',
    equipment: ['Laptop', 'Point of sale tablet'],
    equipmentNote: 'For the new shift lead in Hamra',
    documents: ['Employment contract, signed copy', 'Food handling certificate'],
  },
  ar: {
    company: 'تو شوتس كوفي',
    people: [
      ['ماريا كريستينا', 'أبو غزالة بابادوبولوس'],
      ['عمر', 'حداد'],
      ['نور', 'الصباغ'],
      ['كريم', 'صعب'],
      ['Alexandre-Emmanuel', 'de Villeneuve-Khoury'],
      ['لينا', 'منصور'],
      ['رامي', 'نصار'],
      ['جويل', 'طنوس'],
      ['حسن', 'فقيه'],
      ['يارا', 'عون'],
    ],
    roles: ['مديرة العمليات الإقليمية والتدريب', 'باريستا', 'أمين صندوق', 'خباز'],
    departments: [
      'العمليات وتجربة العملاء',
      'المطبخ',
      'المالية',
      'الموارد البشرية',
      'التسويق',
      'التوصيل',
    ],
    shifts: ['الافتتاح', 'الظهيرة', 'الإغلاق'],
    leaveTypes: ['إجازة سنوية', 'إجازة مرضية', 'إجازة غير مدفوعة'],
    leaveNotes: ['زفاف عائلي في طرابلس', 'موعد طبي', 'سفر'],
    location: 'فرع الحمرا',
    timeEntry: 'جرد المخزون وتسليم المورد',
    overtime: 'تغطية فعالية المساء',
    review: 'تقود فريق الافتتاح جيدًا وتدرب الباريستا الجدد.',
    period: 'الربع الأول 2026',
    cycle: 'تقييم أداء النصف الأول 2026',
    goals: ['تدريب مسؤولَي وردية جديدين', 'خفض هدر الحليب عشرة بالمئة'],
    goalNote: 'يقاس كل شهر مقابل تقرير المخزون.',
    oneOnOne: 'ناقشنا جدول الصيف.',
    topics: ['جدول الصيف', 'تدريب الباريستا'],
    template: 'تهيئة باريستا جديد',
    templateItems: ['توقيع العقد', 'دورة سلامة الغذاء', 'لقاء الفريق'],
    offboarding: ['إعادة المفاتيح والزي', 'تسليم جهات اتصال الموردين'],
    courses: ['سلامة الغذاء والتعامل مع مسببات الحساسية', 'أساسيات فن اللاتيه'],
    benefits: ['تأمين صحي عائلي', 'بدل نقل'],
    provider: 'تأمين الأرز',
    equipment: ['حاسوب محمول', 'جهاز لوحي لنقطة البيع'],
    equipmentNote: 'لمسؤول الوردية الجديد في الحمرا',
    documents: ['عقد العمل، نسخة موقعة', 'شهادة تداول الأغذية'],
  },
} as const;

const stamp = (offset = 0): string => `${hrDay(offset)}T08:00:00Z`;
/** Unix seconds as a string, how HR sends `created_at` and clock times. */
const unix = (offset = 0, time = '08:00'): string =>
  String(Date.parse(`${hrDay(offset)}T${time}:00Z`) / 1000);

/** One person, as both `hr.staff.v1` and `GET /hr/employees` send them. */
export function hrEmployee(overrides: Partial<Staff> = {}): Staff {
  return {
    id: HR_STAFF_ID,
    ownerId: '1',
    departmentId: HR_DEPARTMENT_IDS[0],
    managerStaffId: '0',
    firstName: TEXT.en.people[0][0],
    lastName: TEXT.en.people[0][1],
    email: 'maria.abou-ghazaleh-papadopoulos@two-shots.example',
    phone: '+961 70 000 116',
    role: TEXT.en.roles[0],
    employmentType: 'full_time',
    status: 'active',
    salary: 2450.5,
    hourlyRate: 0,
    overtimeRate: 0,
    startDate: '2021-04-05',
    address: 'Hamra Street, Beirut',
    emergencyContactName: 'Elie Papadopoulos',
    emergencyContactPhone: '+961 70 000 216',
    createdAt: stamp(-900),
    updatedAt: stamp(-10),
    ...overrides,
  };
}

/** Ten people across the departments. The first manages the rest. */
export function hrEmployees(language: MobileLanguage = 'en'): Staff[] {
  const { people, roles } = TEXT[language];
  return people.map(([firstName, lastName], index) =>
    hrEmployee({
      id: HR_STAFF_IDS[index],
      firstName,
      lastName,
      departmentId: HR_DEPARTMENT_IDS[index % HR_DEPARTMENT_IDS.length],
      managerStaffId: index === 0 ? '0' : HR_STAFF_ID,
      ...(index === 0
        ? { role: roles[0] }
        : {
            role: roles[1 + ((index - 1) % (roles.length - 1))],
            email: `employee${index + 1}@two-shots.example`,
            phone: `+961 70 000 ${116 + index}`,
            startDate: `202${index % 6}-0${1 + (index % 9)}-12`,
          }),
      employmentType: index % 4 === 3 ? 'part_time' : 'full_time',
    })
  );
}

const nameOf = (staff: Staff | undefined): string =>
  `${staff?.firstName ?? ''} ${staff?.lastName ?? ''}`.trim();

export function hrDepartment(overrides: Partial<DepartmentPayload> = {}): DepartmentPayload {
  return {
    id: HR_DEPARTMENT_IDS[0],
    ownerId: '1',
    businessId: '1',
    name: TEXT.en.departments[0],
    description: '',
    managerStaffId: HR_STAFF_ID,
    createdAt: stamp(-900),
    updatedAt: stamp(-10),
    ...overrides,
  };
}

/**
 * A shift template: a name and hours, with no person and no date. Shift hours
 * carry seconds, which is what the server sends; only my schedule trims them.
 */
export function hrShift(overrides: Partial<ShiftPayload> = {}): ShiftPayload {
  return {
    id: HR_SHIFT_IDS[0],
    ownerId: '1',
    name: TEXT.en.shifts[0],
    startTime: '09:00:00',
    endTime: '17:00:00',
    color: '#3b82f6',
    status: 'scheduled',
    ...overrides,
  };
}

/** One person's shift on one day, as the schedule and shifts screens list them. */
export function hrAttendanceShift(overrides: Partial<ShiftPayload> = {}): ShiftPayload {
  return hrShift({
    id: '3301',
    name: '',
    staffId: HR_STAFF_ID,
    departmentId: HR_DEPARTMENT_IDS[0],
    date: hrDay(),
    breakDurationMinutes: 30,
    ...overrides,
  });
}

/** One chip on the roster: a person, a shift template and a day. */
export function hrRosterEntry(
  overrides: Partial<ShiftAssignmentPayload> = {}
): ShiftAssignmentPayload {
  return {
    id: '5501',
    ownerId: '1',
    employeeId: HR_STAFF_ID,
    shiftId: HR_SHIFT_IDS[0],
    date: HR_WEEK_START,
    status: 'scheduled',
    createdAt: stamp(-4),
    updatedAt: stamp(-4),
    ...overrides,
  };
}

/** A person already double booked. No default row, since a conflict stops publishing. */
export interface HrRosterConflict {
  employee_id: number;
  date: string;
  conflict_type: string;
  description: string;
}

/** A row of `GET /hr/shifts/my-schedule`, which has no generated contract. */
export interface HrMyShift {
  id: number;
  source: 'shift' | 'assignment';
  date: string;
  start_time: string;
  end_time: string;
  status: string;
  name: string;
  color: string;
  notes: string;
  published: boolean;
}

export function hrMyShift(overrides: Partial<HrMyShift> = {}): HrMyShift {
  return {
    id: 5511,
    source: 'assignment',
    date: hrDay(),
    start_time: '09:00',
    end_time: '17:00',
    status: 'scheduled',
    name: TEXT.en.shifts[0],
    color: '#3b82f6',
    notes: '',
    published: true,
    ...overrides,
  };
}

export function hrAttendanceRecord(
  overrides: Partial<AttendanceRecordPayload> = {}
): AttendanceRecordPayload {
  return {
    id: '9401',
    ownerId: '1',
    employeeId: HR_ME_ID,
    locationId: String(HR_LOCATION_ID),
    date: hrDay(-1),
    clockInAt: unix(-1, '07:02'),
    clockOutAt: unix(-1, '15:10'),
    durationMinutes: 488,
    clockInMethod: 'app',
    isLate: false,
    lateMinutes: 0,
    status: 'present',
    createdAt: unix(-1),
    updatedAt: unix(-1),
    ...overrides,
  };
}

export function hrLeaveType(overrides: Partial<LeaveTypePayload> = {}): LeaveTypePayload {
  return {
    id: HR_LEAVE_TYPE_IDS[0],
    ownerId: '1',
    name: TEXT.en.leaveTypes[0],
    isPaid: true,
    requiresApproval: true,
    accrualRule: 'annual',
    accrualAmount: 15,
    maxCarryoverDays: 5,
    minNoticeDays: 7,
    isActive: true,
    createdAt: unix(-400),
    updatedAt: unix(-400),
    ...overrides,
  };
}

export function hrLeaveRequest(overrides: Partial<LeaveRequestPayload> = {}): LeaveRequestPayload {
  return {
    id: '6101',
    ownerId: '1',
    employeeId: HR_STAFF_ID,
    employeeName: TEXT.en.people[0].join(' '),
    leaveTypeId: HR_LEAVE_TYPE_IDS[0],
    startDate: hrDay(6),
    endDate: hrDay(10),
    totalDays: 5,
    notes: TEXT.en.leaveNotes[0],
    status: 'pending',
    currentApprovalLevel: 1,
    createdAt: unix(-2),
    updatedAt: unix(-2),
    ...overrides,
  };
}

/** An approved absence covering the stubbed today, for the calendar screens. */
export function hrLeaveCalendarEntry(
  overrides: Partial<LeaveRequestPayload> = {}
): LeaveRequestPayload {
  return hrLeaveRequest({
    id: '6140',
    status: 'approved',
    startDate: hrDay(-1),
    endDate: hrDay(2),
    totalDays: 4,
    ...overrides,
  });
}

export function hrLeaveBalance(overrides: Partial<LeaveBalancePayload> = {}): LeaveBalancePayload {
  return {
    id: '6301',
    ownerId: '1',
    employeeId: HR_ME_ID,
    employeeName: TEXT.en.people[1].join(' '),
    leaveTypeId: HR_LEAVE_TYPE_IDS[0],
    year: 2026,
    entitledDays: 15,
    usedDays: 4,
    pendingDays: 1,
    remainingDays: 10,
    createdAt: unix(-60),
    updatedAt: unix(-2),
    ...overrides,
  };
}

export function hrTimeEntry(overrides: Partial<TimeEntryPayload> = {}): TimeEntryPayload {
  return {
    id: '8301',
    ownerId: '1',
    employeeId: HR_ME_ID,
    date: hrDay(),
    durationMinutes: 135,
    startTime: '08:00',
    endTime: '10:15',
    description: TEXT.en.timeEntry,
    isBillable: false,
    status: 'draft',
    source: 'manual',
    createdAt: unix(),
    updatedAt: unix(),
    ...overrides,
  };
}

/** Five working days in a row from `firstDay`, each starting at eight. */
function workWeek(
  employeeId: string,
  firstId: number,
  firstDay: number,
  minutes: number,
  status: string
): TimeEntryPayload[] {
  const two = (value: number): string => String(value).padStart(2, '0');
  return Array.from({ length: 5 }, (_, index) =>
    hrTimeEntry({
      id: String(firstId + index),
      employeeId,
      date: hrDay(firstDay + index),
      durationMinutes: minutes,
      endTime: `${two(8 + Math.floor(minutes / 60))}:${two(minutes % 60)}`,
      status,
    })
  );
}

/** Its total is what its entries add up to, unless a spec sets one. */
export function hrTimesheet(overrides: Partial<TimesheetPayload> = {}): TimesheetPayload {
  const entries = overrides.entries ?? workWeek(HR_STAFF_ID, 8311, -9, 483, 'submitted');
  return {
    id: HR_TIMESHEET_ID,
    ownerId: '1',
    employeeId: HR_STAFF_ID,
    periodStart: hrDay(-9),
    periodEnd: hrDay(-3),
    status: 'submitted',
    currentApprovalLevel: 1,
    submittedAt: unix(-2),
    totalMinutes: entries.reduce((total, entry) => total + (entry.durationMinutes ?? 0), 0),
    createdAt: unix(-9),
    updatedAt: unix(-2),
    ...overrides,
    entries,
  };
}

export function hrOvertimeRequest(
  overrides: Partial<OvertimeRequestPayload> = {}
): OvertimeRequestPayload {
  return {
    id: '7101',
    ownerId: '1',
    employeeId: HR_STAFF_ID,
    date: hrDay(-2),
    plannedExtraMinutes: 150,
    reason: TEXT.en.overtime,
    status: 'pending',
    currentApprovalLevel: 1,
    createdAt: unix(-3),
    updatedAt: unix(-3),
    ...overrides,
  };
}

const cents = (amount: number): number => Math.round(amount * 100) / 100;

const gross = ({ basePay, overtimePay, bonuses }: PayrollEntryPayload): number =>
  (basePay ?? 0) + (overtimePay ?? 0) + (bonuses ?? 0);

/** Its net pay follows from the other amounts, unless a spec sets one. */
export function hrPayrollEntry(overrides: Partial<PayrollEntryPayload> = {}): PayrollEntryPayload {
  const entry: PayrollEntryPayload = {
    id: '4801',
    payrollRunId: HR_PAYROLL_RUN_ID,
    employeeId: HR_STAFF_ID,
    basePay: 22450.5,
    overtimePay: 120.25,
    deductions: 85.75,
    bonuses: 100,
    hoursWorked: 168,
    overtimeHours: 6,
    createdAt: unix(-11),
    updatedAt: unix(-11),
    ...overrides,
  };
  return { netPay: cents(gross(entry) - (entry.deductions ?? 0)), ...entry };
}

/** One entry per base pay, for the first people on the staff list. */
const payrollEntries = (
  runId: string,
  firstId: number,
  basePays: number[]
): PayrollEntryPayload[] =>
  basePays.map((basePay, index) =>
    hrPayrollEntry({
      id: String(firstId + index * 6),
      payrollRunId: runId,
      employeeId: HR_STAFF_IDS[index],
      basePay,
    })
  );

/**
 * A six figure run for the whole staff, with totals added up from its entries.
 * The self-service routes answer with approved and exported runs only.
 */
export function hrPayrollRun(overrides: Partial<PayrollRunPayload> = {}): PayrollRunPayload {
  const entries =
    overrides.entries ??
    payrollEntries(
      overrides.id ?? HR_PAYROLL_RUN_ID,
      4801,
      [22450.5, 1840.4, 18320.75, 15980, 14260.5, 12750.25, 11980, 10440.6, 9875.3, 9320]
    );
  return {
    id: HR_PAYROLL_RUN_ID,
    ownerId: '1',
    periodStart: '2026-02-01',
    periodEnd: '2026-02-28',
    status: 'approved',
    createdBy: '1',
    approvedBy: '1',
    totalGross: cents(entries.reduce((total, entry) => total + gross(entry), 0)),
    totalNet: cents(entries.reduce((total, entry) => total + (entry.netPay ?? 0), 0)),
    createdAt: unix(-11),
    updatedAt: unix(-10),
    ...overrides,
    entries,
  };
}

/** A row of the older payroll list, which Operations still reads. Its ids are numbers. */
export function hrPayrollRecord(overrides: Partial<PayrollRecord> = {}): PayrollRecord {
  return {
    id: 4901,
    ownerId: 1,
    staffId: Number(HR_STAFF_ID),
    periodStart: '2026-02-01',
    periodEnd: '2026-02-28',
    periodLabel: 'February 2026',
    regularHours: 168,
    overtimeHours: 6,
    basePay: 22450.5,
    overtimePay: 120.25,
    bonuses: 100,
    deductions: 85.75,
    taxWithheld: 0,
    netPay: 22585,
    status: 'pending',
    createdAt: stamp(-11),
    ...overrides,
  };
}

export function hrReview(overrides: Partial<Review> = {}): Review {
  return {
    id: '3601',
    ownerId: '1',
    staffId: HR_STAFF_ID,
    reviewerId: HR_ME_ID,
    period: TEXT.en.period,
    rating: 4,
    goalsRating: 4,
    valuesRating: 5,
    skillsRating: 4,
    notes: TEXT.en.review,
    status: 'submitted',
    createdAt: stamp(-6),
    updatedAt: stamp(-6),
    ...overrides,
  };
}

export function hrOneOnOne(overrides: Partial<OneOnOne> = {}): OneOnOne {
  return {
    id: '3701',
    ownerId: '1',
    managerId: HR_ME_ID,
    staffId: HR_STAFF_ID,
    scheduledAt: `${hrDay(1)}T11:00:00Z`,
    notes: TEXT.en.oneOnOne,
    actionItems: JSON.stringify(TEXT.en.topics),
    status: 'scheduled',
    createdAt: stamp(-3),
    ...overrides,
  };
}

export function hrReviewCycle(overrides: Partial<ReviewCyclePayload> = {}): ReviewCyclePayload {
  return {
    id: HR_REVIEW_CYCLE_ID,
    ownerId: '1',
    name: TEXT.en.cycle,
    type: 'mid_year',
    periodStart: '2026-01-01',
    periodEnd: '2026-06-30',
    status: 'open',
    createdAt: unix(-30),
    updatedAt: unix(-20),
    ...overrides,
  };
}

export function hrPerformanceReview(
  overrides: Partial<PerformanceReviewPayload> = {}
): PerformanceReviewPayload {
  return {
    id: '3801',
    ownerId: '1',
    employeeId: HR_STAFF_ID,
    reviewCycleId: HR_REVIEW_CYCLE_ID,
    reviewerEmployeeId: HR_ME_ID,
    reviewType: 'manager',
    overallRating: '4',
    narrative: TEXT.en.review,
    status: 'submitted',
    createdAt: unix(-15),
    updatedAt: unix(-4),
    ...overrides,
  };
}

export function hrGoal(overrides: Partial<ReviewGoalPayload> = {}): ReviewGoalPayload {
  return {
    id: '3901',
    ownerId: '1',
    employeeId: HR_ME_ID,
    reviewCycleId: HR_REVIEW_CYCLE_ID,
    title: TEXT.en.goals[0],
    description: TEXT.en.goalNote,
    weight: 40,
    successCriteria: '',
    status: 'active',
    createdAt: unix(-15),
    updatedAt: unix(-4),
    ...overrides,
  };
}

/** A row of `GET /hr/documents` without an employee, which answers a bare array. */
export interface HrDocument {
  id: number;
  staff_id: number;
  staff_name: string;
  name: string;
  type: string;
  uploaded_at: string;
  expires_at?: string;
  size_kb: number;
  url?: string;
}

export function hrDocument(overrides: Partial<HrDocument> = {}): HrDocument {
  return {
    id: 2601,
    staff_id: Number(HR_STAFF_ID),
    staff_name: TEXT.en.people[0].join(' '),
    name: TEXT.en.documents[0],
    type: 'Contract',
    uploaded_at: hrDay(-40),
    expires_at: hrDay(18),
    size_kb: 284,
    ...overrides,
  };
}

/** A row of `GET /hr/shifts/breaks`. */
export interface HrBreak {
  id: number;
  employee_id: number;
  staff_id: number;
  staff_name: string;
  type: 'Lunch' | 'Short' | 'Other';
  start: string;
  end?: string;
  duration_min?: number;
}

/** A row of the shift swaps tab in Operations. */
export interface HrSwap {
  id: number;
  requesterId: number;
  requester: string;
  targetId: number;
  target: string;
  shiftDay: string;
  reason: string;
  status: 'Pending' | 'Accepted' | 'Rejected';
}

/** A row of the overtime alerts tab in Operations. */
export interface HrOvertimeAlert {
  id: number;
  staffId: number;
  staffName: string;
  hoursThisWeek: number;
  threshold: number;
  triggeredAt: string;
}

/** An onboarding or offboarding task of the older checklist. */
export interface HrChecklistTask {
  id: number;
  staffId: number;
  staffName: string;
  task: string;
  category: string;
  completed: boolean;
  dueDate?: string;
}

export interface HrTrainingProgress {
  id: number;
  staffId: number;
  staffName: string;
  courseId: number;
  courseName: string;
  progress: number;
  completedAt?: string;
}

export interface HrBenefitEnrollmentRow {
  id: number;
  staffId: number;
  staffName: string;
  planId: number;
  planName: string;
  startedAt: string;
  status: 'Active' | 'Pending' | 'Waived';
}

/** What `GET /hr/config` holds. A null `setup_completed_at` opens the setup wizard. */
export interface HrConfig {
  id: number;
  owner_id: number;
  company_name: string;
  time_tracking_model: string;
  setup_completed_at: number | null;
  default_currency: string;
  default_timezone: string;
  overtime_enabled: boolean;
  directory_enabled: boolean;
  payroll_enabled: boolean;
  payroll_configured: boolean;
  payroll_period: string;
  created_at: number;
  /** The server does not send it, so the equipment screens stay shut unless a spec sets it. */
  equipment_enabled?: boolean;
}

export function hrConfig(overrides: Partial<HrConfig> = {}): HrConfig {
  return {
    id: 1,
    owner_id: 1,
    company_name: TEXT.en.company,
    time_tracking_model: 'both',
    setup_completed_at: Number(unix(-400)),
    default_currency: 'USD',
    default_timezone: 'Asia/Beirut',
    overtime_enabled: true,
    directory_enabled: true,
    payroll_enabled: true,
    payroll_configured: true,
    payroll_period: 'monthly',
    created_at: Number(unix(-400)),
    ...overrides,
  };
}

/** Twelve roster chips over the stubbed week, for the first five people. */
export function hrRoster(): ShiftAssignmentPayload[] {
  // [person, shift template, days from Monday]
  const rows: [number, number, number][] = [
    [0, 0, 0],
    [0, 0, 2],
    [0, 2, 4],
    [1, 1, 0],
    [1, 1, 1],
    [1, 0, 3],
    [2, 2, 1],
    [2, 2, 2],
    [3, 0, 5],
    [3, 1, 6],
    [4, 2, 0],
    [4, 0, 4],
  ];
  return rows.map(([person, shift, day], index) =>
    hrRosterEntry({
      id: String(5501 + index * 3),
      employeeId: HR_STAFF_IDS[person],
      shiftId: HR_SHIFT_IDS[shift],
      date: hrDay(day - 2),
    })
  );
}

export interface HrWorkspaceOptions {
  language?: MobileLanguage;
  /** Passed to `stubMobileSession`. The owner with every app by default. */
  session?: Omit<NonNullable<Parameters<typeof stubMobileSession>[2]>, 'language'>;
  /** The page's clock starts here and keeps running. `null` leaves the real clock. */
  now?: string | Date | null;
  config?: HrConfig;
  setupSteps?: { step_key: string; completed_at: number | null }[];
  dashboardStats?: DashboardStats;
  staff?: Staff[];
  /** The signed in member's own employee id. `null` when they have no record. */
  myEmployeeId?: string | null;
  departments?: DepartmentPayload[];
  locations?: { id: number; name: string; address: string; is_default: boolean }[];
  shifts?: ShiftPayload[];
  attendanceShifts?: ShiftPayload[];
  roster?: ShiftAssignmentPayload[];
  rosterConflicts?: HrRosterConflict[];
  mySchedule?: HrMyShift[];
  availability?: AvailabilityPayload[];
  breaks?: HrBreak[];
  /** The server ignores these two views today, so both are empty unless a spec sets them. */
  swaps?: HrSwap[];
  overtimeAlerts?: HrOvertimeAlert[];
  attendance?: AttendanceRecordPayload[];
  leaveTypes?: LeaveTypePayload[];
  leaveBalances?: LeaveBalancePayload[];
  leaveRequests?: LeaveRequestPayload[];
  leaveCalendar?: LeaveRequestPayload[];
  timeEntries?: TimeEntryPayload[];
  timesheets?: TimesheetPayload[];
  overtimeRequests?: OvertimeRequestPayload[];
  payrollRuns?: PayrollRunPayload[];
  payrollRecords?: PayrollRecord[];
  reviews?: Review[];
  oneOnOnes?: OneOnOne[];
  reviewCycles?: ReviewCyclePayload[];
  performanceReviews?: PerformanceReviewPayload[];
  goals?: ReviewGoalPayload[];
  checklistTemplates?: ChecklistTemplatePayload[];
  checklists?: EmployeeChecklistPayload[];
  onboardingTasks?: HrChecklistTask[];
  offboardingTasks?: HrChecklistTask[];
  courses?: TrainingCourse[];
  trainingProgress?: HrTrainingProgress[];
  benefits?: BenefitPlan[];
  myBenefits?: BenefitEnrollment[];
  benefitEnrollments?: HrBenefitEnrollmentRow[];
  equipmentRequests?: EquipmentRequestPayload[];
  assets?: AssetPayload[];
  documents?: HrDocument[];
  employeeDocuments?: EmployeeDocumentPayload[];
}

/** The datasets the stubs answer with, after defaults: read ids and names from here. */
export type HrWorkspace = Required<Omit<HrWorkspaceOptions, 'session' | 'now'>>;

const escapeForPattern = (path: string): string => path.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');

/** Matches one API path exactly, with any query. `:id` stands for a numeric id. */
const api = (path: string): RegExp =>
  new RegExp(`localhost:9999${escapeForPattern(path).replace(/:id/g, '(\\d+)')}(\\?.*)?$`);

function resolve(options: HrWorkspaceOptions): HrWorkspace {
  const language = options.language ?? 'en';
  const text = TEXT[language];
  const staff = options.staff ?? hrEmployees(language);
  const long = nameOf(staff[0]);
  const me = nameOf(staff[1]);
  const shifts = options.shifts ?? [
    hrShift({ name: text.shifts[0] }),
    hrShift({
      id: HR_SHIFT_IDS[1],
      name: text.shifts[1],
      startTime: '12:00:00',
      endTime: '20:00:00',
      color: '#10b981',
    }),
    hrShift({
      id: HR_SHIFT_IDS[2],
      name: text.shifts[2],
      startTime: '16:00:00',
      endTime: '23:30:00',
      color: '#f59e0b',
    }),
  ];
  const leaveRequests = options.leaveRequests ?? [
    hrLeaveRequest({ employeeName: long, notes: text.leaveNotes[0] }),
    hrLeaveRequest({
      id: '6113',
      employeeId: HR_ME_ID,
      employeeName: me,
      leaveTypeId: HR_LEAVE_TYPE_IDS[1],
      startDate: hrDay(-12),
      endDate: hrDay(-12),
      totalDays: 1,
      notes: text.leaveNotes[1],
      status: 'approved',
    }),
    hrLeaveRequest({
      id: '6127',
      employeeId: HR_STAFF_IDS[3],
      employeeName: nameOf(staff[3]),
      leaveTypeId: HR_LEAVE_TYPE_IDS[2],
      startDate: hrDay(20),
      endDate: hrDay(21),
      totalDays: 2,
      notes: text.leaveNotes[2],
      status: 'rejected',
    }),
  ];
  const templateItems = text.templateItems.map((title, index) => ({
    id: String(2111 + index),
    ownerId: '1',
    templateId: '2101',
    title,
    assigneeRole: 'manager',
    dueOffsetDays: index + 1,
    requiresAttachment: index === 0,
  }));
  const timeEntries = options.timeEntries ?? [
    hrTimeEntry({ description: text.timeEntry }),
    hrTimeEntry({
      id: '8308',
      date: hrDay(-1),
      durationMinutes: 475,
      startTime: '09:00',
      endTime: '16:55',
      description: text.timeEntry,
      status: 'approved',
    }),
  ];
  return {
    language,
    config: options.config ?? hrConfig({ company_name: text.company }),
    setupSteps:
      options.setupSteps ??
      [
        'company_profile',
        'work_schedule',
        'org_structure',
        'locations',
        'roles_permissions',
        'payroll',
        'notifications',
        'employees',
      ].map((step_key) => ({ step_key, completed_at: Number(unix(-400)) })),
    dashboardStats: options.dashboardStats ?? {
      totalStaff: String(staff.length),
      onShiftToday: '3',
      pendingTimeOff: '1',
      payrollDraft: '1',
    },
    staff,
    myEmployeeId: options.myEmployeeId === undefined ? HR_ME_ID : options.myEmployeeId,
    departments:
      options.departments ??
      text.departments.map((name, index) =>
        hrDepartment({
          id: HR_DEPARTMENT_IDS[index],
          name,
          managerStaffId: index < 2 ? HR_STAFF_IDS[index] : '0',
        })
      ),
    locations: options.locations ?? [
      { id: HR_LOCATION_ID, name: text.location, address: 'Hamra, Beirut', is_default: true },
    ],
    shifts,
    attendanceShifts:
      options.attendanceShifts ??
      [
        [0, 0, 'completed'],
        [1, 0, 'completed'],
        [0, 2, 'in_progress'],
        [1, 2, 'scheduled'],
        [2, 2, 'absent'],
        [3, 3, 'scheduled'],
        [4, 4, 'cancelled'],
      ].map(([person, day, status], index) =>
        hrAttendanceShift({
          id: String(3301 + index * 7),
          staffId: HR_STAFF_IDS[Number(person)],
          date: hrDay(Number(day) - 2),
          startTime: index % 2 === 0 ? '09:00:00' : '12:00:00',
          endTime: index % 2 === 0 ? '17:00:00' : '20:00:00',
          status: String(status),
        })
      ),
    roster: options.roster ?? hrRoster(),
    rosterConflicts: options.rosterConflicts ?? [],
    mySchedule: options.mySchedule ?? [
      hrMyShift({
        id: 5510,
        date: hrDay(-2),
        status: 'completed',
        name: text.shifts[1],
        start_time: '12:00',
        end_time: '20:00',
      }),
      hrMyShift({ name: text.shifts[0] }),
      hrMyShift({ id: 5519, date: hrDay(1), name: text.shifts[0] }),
    ],
    availability: options.availability ?? [
      {
        id: '5701',
        staffId: HR_STAFF_ID,
        ownerId: '1',
        dayOfWeek: 0,
        startTime: '08:00',
        endTime: '16:00',
        isAvailable: true,
      },
      {
        id: '5708',
        staffId: HR_STAFF_IDS[3],
        ownerId: '1',
        specificDate: hrDay(3),
        startTime: '00:00',
        endTime: '23:59',
        isAvailable: false,
      },
    ],
    breaks: options.breaks ?? [
      {
        id: 5801,
        employee_id: Number(HR_STAFF_ID),
        staff_id: Number(HR_STAFF_ID),
        staff_name: long,
        type: 'Lunch',
        start: `${hrDay()}T09:10:00Z`,
        end: `${hrDay()}T09:40:00Z`,
        duration_min: 30,
      },
    ],
    swaps: options.swaps ?? [],
    overtimeAlerts: options.overtimeAlerts ?? [],
    attendance: options.attendance ?? [
      hrAttendanceRecord(),
      hrAttendanceRecord({
        id: '9409',
        date: hrDay(-2),
        clockInAt: unix(-2, '07:34'),
        clockOutAt: unix(-2, '15:02'),
        durationMinutes: 448,
        clockInMethod: 'gps',
        isLate: true,
        lateMinutes: 34,
        status: 'partial',
      }),
    ],
    leaveTypes:
      options.leaveTypes ??
      text.leaveTypes.map((name, index) =>
        hrLeaveType({ id: HR_LEAVE_TYPE_IDS[index], name, isPaid: index < 2 })
      ),
    leaveBalances: options.leaveBalances ?? [
      hrLeaveBalance({ employeeName: me }),
      hrLeaveBalance({
        id: '6308',
        employeeName: me,
        leaveTypeId: HR_LEAVE_TYPE_IDS[1],
        entitledDays: 10,
        usedDays: 1,
        pendingDays: 0,
        remainingDays: 9,
      }),
      hrLeaveBalance({
        id: '6315',
        employeeId: HR_STAFF_ID,
        employeeName: long,
        entitledDays: 20,
        usedDays: 6,
        pendingDays: 5,
        remainingDays: 9,
      }),
    ],
    leaveRequests,
    leaveCalendar: options.leaveCalendar ?? [
      hrLeaveCalendarEntry({ employeeName: long, notes: text.leaveNotes[0] }),
      hrLeaveCalendarEntry({
        id: '6151',
        employeeId: HR_STAFF_IDS[5],
        employeeName: nameOf(staff[5]),
        leaveTypeId: HR_LEAVE_TYPE_IDS[1],
        startDate: hrDay(9),
        endDate: hrDay(9),
        totalDays: 1,
        notes: text.leaveNotes[1],
      }),
    ],
    timeEntries,
    timesheets: options.timesheets ?? [
      hrTimesheet(),
      hrTimesheet({
        id: '826',
        employeeId: HR_ME_ID,
        periodStart: hrDay(-16),
        periodEnd: hrDay(-10),
        status: 'approved',
        entries: workWeek(HR_ME_ID, 8331, -16, 456, 'approved'),
      }),
      hrTimesheet({
        id: '805',
        employeeId: HR_ME_ID,
        periodStart: HR_WEEK_START,
        periodEnd: hrDay(4),
        status: 'draft',
        submittedAt: undefined,
        entries: timeEntries.filter(
          ({ employeeId, date }) => employeeId === HR_ME_ID && (date ?? '') >= HR_WEEK_START
        ),
      }),
    ],
    overtimeRequests: options.overtimeRequests ?? [
      hrOvertimeRequest({ reason: text.overtime }),
      hrOvertimeRequest({
        id: '7114',
        employeeId: HR_ME_ID,
        date: hrDay(-9),
        plannedExtraMinutes: 60,
        reason: text.overtime,
        status: 'approved',
        multiplierApplied: 1.5,
      }),
    ],
    payrollRuns: options.payrollRuns ?? [
      hrPayrollRun(),
      hrPayrollRun({
        id: '447',
        periodStart: '2026-03-01',
        periodEnd: '2026-03-31',
        status: 'draft',
        approvedBy: '0',
        entries: payrollEntries('447', 4871, [11225.25, 1840.4, 9160.4, 7990]),
      }),
    ],
    payrollRecords: options.payrollRecords ?? [
      hrPayrollRecord(),
      hrPayrollRecord({
        id: 4913,
        staffId: Number(HR_ME_ID),
        basePay: 1840.4,
        netPay: 1974.9,
        status: 'paid',
        paidAt: stamp(-9),
      }),
    ],
    reviews: options.reviews ?? [
      hrReview({ period: text.period, notes: text.review }),
      hrReview({
        id: '3617',
        staffId: HR_STAFF_IDS[3],
        period: text.period,
        notes: text.review,
        rating: 3,
        status: 'draft',
      }),
    ],
    oneOnOnes: options.oneOnOnes ?? [
      hrOneOnOne({ notes: text.oneOnOne, actionItems: JSON.stringify(text.topics) }),
      hrOneOnOne({
        id: '3716',
        staffId: HR_STAFF_IDS[3],
        scheduledAt: `${hrDay(-7)}T11:00:00Z`,
        notes: text.oneOnOne,
        actionItems: JSON.stringify(text.topics),
        status: 'completed',
      }),
    ],
    reviewCycles: options.reviewCycles ?? [hrReviewCycle({ name: text.cycle })],
    performanceReviews: options.performanceReviews ?? [
      hrPerformanceReview({ narrative: text.review }),
      hrPerformanceReview({
        id: '3812',
        employeeId: HR_ME_ID,
        reviewerEmployeeId: HR_ME_ID,
        reviewType: 'self',
        overallRating: '',
        narrative: '',
        status: 'draft',
      }),
    ],
    goals:
      options.goals ??
      text.goals.map((title, index) =>
        hrGoal({
          id: String(3901 + index * 8),
          title,
          description: text.goalNote,
          weight: 40 + index * 20,
        })
      ),
    checklistTemplates: options.checklistTemplates ?? [
      {
        id: '2101',
        ownerId: '1',
        name: text.template,
        triggerType: 'onboarding',
        items: templateItems,
        createdAt: unix(-100),
        updatedAt: unix(-100),
      },
    ],
    checklists: options.checklists ?? [
      {
        id: '2201',
        ownerId: '1',
        employeeId: HR_STAFF_IDS[9],
        templateId: '2101',
        triggeredAt: unix(-6),
        items: templateItems.map((item, index) => ({
          id: String(2211 + index),
          ownerId: '1',
          employeeChecklistId: '2201',
          checklistItemId: item.id,
          assignedToEmployeeId: HR_STAFF_IDS[9],
          dueDate: hrDay(index - 1),
          status: index === 0 ? 'complete' : 'pending',
          completedAt: index === 0 ? unix(-3) : undefined,
        })),
        createdAt: unix(-6),
        updatedAt: unix(-3),
      },
    ],
    onboardingTasks: options.onboardingTasks ?? [
      {
        id: 2301,
        staffId: Number(HR_STAFF_IDS[9]),
        staffName: nameOf(staff[9]),
        task: text.templateItems[0],
        category: 'Paperwork',
        completed: false,
        dueDate: hrDay(2),
      },
    ],
    offboardingTasks:
      options.offboardingTasks ??
      text.offboarding.map((task, index) => ({
        id: 2401 + index * 6,
        staffId: Number(HR_STAFF_IDS[8]),
        staffName: nameOf(staff[8]),
        task,
        category: index === 0 ? 'Equipment' : 'Knowledge transfer',
        completed: index === 1,
        dueDate: hrDay(3 + index),
      })),
    courses: options.courses ?? [
      {
        id: '1801',
        ownerId: '1',
        name: text.courses[0],
        description: 'Safety',
        durationHours: 3,
        isRequired: true,
        createdAt: stamp(-90),
      },
      {
        id: '1809',
        ownerId: '1',
        name: text.courses[1],
        description: 'Skills',
        durationHours: 1.5,
        isRequired: false,
        createdAt: stamp(-80),
      },
    ],
    trainingProgress: options.trainingProgress ?? [
      {
        id: 1901,
        staffId: Number(HR_STAFF_ID),
        staffName: long,
        courseId: 1801,
        courseName: text.courses[0],
        progress: 60,
      },
    ],
    benefits:
      options.benefits ??
      text.benefits.map((name, index) => ({
        id: String(1601 + index * 5),
        ownerId: '1',
        name,
        type: index === 0 ? 'health' : 'transport',
        provider: text.provider,
        costEmployer: 80.5,
        costEmployee: 24.75 + index,
        isActive: true,
        createdAt: stamp(-200),
      })),
    myBenefits: options.myBenefits ?? [
      {
        id: '1701',
        ownerId: '1',
        employeeId: HR_ME_ID,
        planId: '1601',
        status: 'active',
        enrolledAt: stamp(-50),
      },
    ],
    benefitEnrollments: options.benefitEnrollments ?? [
      {
        id: 1711,
        staffId: Number(HR_STAFF_ID),
        staffName: long,
        planId: 1601,
        planName: text.benefits[0],
        startedAt: hrDay(-50),
        status: 'Active',
      },
    ],
    equipmentRequests: options.equipmentRequests ?? [
      {
        id: '1401',
        ownerId: '1',
        employeeId: HR_STAFF_ID,
        equipmentType: text.equipment[0],
        description: text.equipmentNote,
        urgency: 'medium',
        neededByDate: hrDay(9),
        status: 'pending',
        currentApprovalLevel: 1,
        createdAt: unix(-2),
        updatedAt: unix(-2),
      },
    ],
    assets: options.assets ?? [
      {
        id: '1501',
        ownerId: '1',
        employeeId: HR_STAFF_ID,
        name: text.equipment[1],
        serialNumber: 'SN-2025-00418-LB',
        assignedDate: hrDay(-70),
        condition: 'good',
        createdAt: unix(-70),
        updatedAt: unix(-70),
      },
    ],
    documents: options.documents ?? [
      hrDocument({ staff_name: long, name: text.documents[0] }),
      hrDocument({
        id: 2614,
        staff_id: Number(HR_STAFF_IDS[3]),
        staff_name: nameOf(staff[3]),
        name: text.documents[1],
        type: 'Other',
        expires_at: undefined,
        size_kb: 96,
      }),
    ],
    employeeDocuments: options.employeeDocuments ?? [
      {
        id: '2601',
        ownerId: '1',
        employeeId: HR_STAFF_ID,
        documentType: 'contract',
        name: text.documents[0],
        storageMode: 'internal',
        expiryDate: hrDay(18),
        uploadedBy: '1',
        uploadedAt: unix(-40),
        createdAt: unix(-40),
        updatedAt: unix(-40),
      },
    ],
  };
}

/**
 * Signs in through `stubMobileSession` and answers every read the HR layout
 * and its screens make. Timesheet and payroll totals are added up from their
 * entries; the dashboard counts, leave balances and performance figures are
 * fixed. Call before `page.goto`.
 * Only reads are answered, so a write nobody stubbed still fails as a
 * TEST_LEAK. A later `page.route` for the same URL wins over these.
 */
export async function stubHrWorkspace(
  page: Page,
  context: BrowserContext,
  options: HrWorkspaceOptions = {}
): Promise<HrWorkspace> {
  const data = resolve(options);
  const { language } = data;
  await stubMobileSession(page, context, { ...options.session, language });
  if (options.now !== null) await page.clock.install({ time: options.now ?? HR_NOW });

  const read = async (
    path: string,
    answer: (url: URL, id: string) => object | null
  ): Promise<void> => {
    const pattern = api(path);
    await page.route(pattern, (route: Route) => {
      if (route.request().method() !== 'GET') return route.fallback();
      const url = new URL(route.request().url());
      const json = answer(url, pattern.exec(url.href)?.[1] ?? '');
      return json
        ? route.fulfill({ json })
        : route.fulfill({ status: 404, json: { error: 'not_found' } });
    });
  };
  const paged = (total: number) => ({ total, limit: 100, offset: 0 });
  /** Keeps the rows whose field equals the query value, when the query has one. */
  const where = <T extends object>(rows: T[], url: URL, param: string, key: keyof T): T[] => {
    const value = url.searchParams.get(param);
    return value ? rows.filter((row) => String(row[key]) === value) : rows;
  };

  await read('/hub/subscription/v1/my', () =>
    encodeGetMySubscriptionResponse({
      subscription: {
        id: '1',
        planName: 'Business',
        planSlug: 'business',
        apps: options.session?.appIds ?? ALL_APP_IDS,
        status: 'active',
        seatCount: data.staff.length,
      },
    })
  );
  await read('/hr/config', () => ({ config: data.config }));
  await read('/hr/setup/status', () => ({
    is_complete: data.config.setup_completed_at !== null,
    steps: data.setupSteps,
  }));
  await read('/hr/dashboard/v1/dashboard', () =>
    encodeGetHRDashboardResponse({ stats: data.dashboardStats })
  );
  await read('/hr/dashboard/v1/dashboard/widgets', () =>
    encodeGetDashboardWidgetsResponse({ widgets: [], data: {} })
  );

  // People.
  await read('/hr/staff/v1/staff', (url) => {
    const inDepartment = where(data.staff, url, 'department_id', 'departmentId');
    return encodeListStaffResponse({ staff: where(inDepartment, url, 'status', 'status') });
  });
  await read('/hr/staff/v1/staff/:id', (_url, id) => {
    const staff = data.staff.find((row) => row.id === id);
    return staff ? encodeGetStaffResponse({ staff }) : null;
  });
  await read('/hr/employees', (url) => {
    const limit = Number(url.searchParams.get('limit') ?? 50);
    const offset = Number(url.searchParams.get('offset') ?? 0);
    return {
      employees: data.staff.slice(offset, offset + limit).map(encodeStaff),
      total: data.staff.length,
      limit,
      offset,
    };
  });
  await read('/hr/employees/:id', (_url, id) => {
    const employee = data.staff.find((row) => row.id === id);
    return employee ? { employee: encodeStaff(employee) } : null;
  });
  await read('/hr/employees/me', () =>
    data.myEmployeeId === null ? null : { employee: { id: Number(data.myEmployeeId) } }
  );
  await read('/hr/department/v1/departments', () =>
    encodeListDepartmentsResponse({ departments: data.departments })
  );
  await read('/hr/locations', () => ({ locations: data.locations }));

  // Shifts and attendance.
  await read('/hr/shifts', (url) => {
    const view = url.searchParams.get('view');
    if (view === 'swaps' && data.swaps.length > 0) return data.swaps;
    if (view === 'overtime' && data.overtimeAlerts.length > 0) return data.overtimeAlerts;
    const kind = url.searchParams.get('kind');
    const rows = [
      ...(kind === 'attendance' ? [] : data.shifts),
      ...(kind === 'template' ? [] : data.attendanceShifts),
    ];
    const shifts = where(rows, url, 'date', 'date');
    return encodeListShiftsResponse({ shifts, ...paged(shifts.length) });
  });
  await read('/hr/shifts/roster', (url) => {
    const start = url.searchParams.get('week_start') ?? HR_WEEK_START;
    const end = hrDay(6, `${start}T12:00:00Z`);
    const inWeek = (date: string | undefined): boolean => !!date && date >= start && date <= end;
    const conflicts = data.rosterConflicts.filter((row) => inWeek(row.date));
    return {
      assignments: data.roster.filter((row) => inWeek(row.date)).map(encodeShiftAssignmentPayload),
      conflicts: conflicts.length > 0 ? conflicts : null,
    };
  });
  await read('/hr/shifts/my-schedule', (url) => {
    const start = url.searchParams.get('week_start') ?? HR_WEEK_START;
    const end = hrDay(6, `${start}T12:00:00Z`);
    return {
      week_start: start,
      shifts: data.mySchedule.filter((row) => row.date >= start && row.date <= end),
    };
  });
  await read('/hr/shifts/breaks', () => ({ breaks: data.breaks }));
  await read('/hr/shifts/availability', () =>
    encodeListAvailabilityResponse({
      entries: data.availability,
      ...paged(data.availability.length),
    })
  );
  await read('/hr/attendance/v1/attendance', (url) => {
    const records = where(data.attendance, url, 'date', 'date');
    return encodeListAttendanceResponse({ records, ...paged(records.length) });
  });

  // Leave.
  await read('/hr/leave/v1/types', () =>
    encodeListLeaveTypesResponse({
      leaveTypes: data.leaveTypes,
      ...paged(data.leaveTypes.length),
    })
  );
  await read('/hr/leave/v1/balances', (url) => {
    const balances = where(data.leaveBalances, url, 'employee_id', 'employeeId');
    return encodeListLeaveBalancesResponse({ balances, ...paged(balances.length) });
  });
  await read('/hr/leave/v1/requests', (url) => {
    const mine = where(data.leaveRequests, url, 'employee_id', 'employeeId');
    const requests = where(mine, url, 'status', 'status');
    return encodeListLeaveRequestsResponse({ requests, ...paged(requests.length) });
  });
  await read('/hr/leave/calendar', (url) => {
    const from = url.searchParams.get('date_from') ?? '';
    const to = url.searchParams.get('date_to') ?? '9999';
    const requests = data.leaveCalendar.filter(
      (row) => (row.endDate ?? '') >= from && (row.startDate ?? '') <= to
    );
    const { requests: encoded } = encodeListLeaveRequestsResponse({ requests });
    return { requests: encoded ?? [] };
  });

  // Time.
  await read('/hr/time-entries', (url) => {
    const mine = where(data.timeEntries, url, 'employee_id', 'employeeId');
    // `date` asks for the seven days that start on it.
    const from = url.searchParams.get('date') ?? '';
    const to = from ? hrDay(6, `${from}T12:00:00Z`) : '9999';
    const entries = mine.filter((row) => (row.date ?? '') >= from && (row.date ?? '') <= to);
    return encodeListTimeEntriesResponse({ entries, ...paged(entries.length) });
  });
  await read('/hr/timesheets', (url) => {
    const mine = where(data.timesheets, url, 'employee_id', 'employeeId');
    const timesheets = where(mine, url, 'status', 'status');
    return encodeListTimesheetsResponse({ timesheets, ...paged(timesheets.length) });
  });
  await read('/hr/timesheets/:id', (_url, id) => {
    const timesheet = data.timesheets.find((row) => row.id === id);
    return timesheet ? { timesheet: encodeTimesheetPayload(timesheet) } : null;
  });
  await read('/hr/overtime/v1/requests', (url) => {
    const mine = where(data.overtimeRequests, url, 'employee_id', 'employeeId');
    const requests = where(mine, url, 'status', 'status');
    return encodeListOvertimeRequestsResponse({ requests, ...paged(requests.length) });
  });

  // Payroll. The self-service routes see approved and exported runs, own entry only.
  const myRuns = (): PayrollRunPayload[] =>
    data.payrollRuns
      .filter((run) => run.status === 'approved' || run.status === 'exported')
      .map((run) => ({
        ...run,
        entries: (run.entries ?? []).filter((entry) => entry.employeeId === data.myEmployeeId),
      }))
      .filter((run) => run.entries.length > 0);
  await read('/hr/payroll/config', () => ({
    config: {
      id: 1,
      owner_id: 1,
      period_type: data.config.payroll_period,
      pay_day_of_month: 28,
      overtime_enabled: data.config.overtime_enabled,
      created_at: data.config.created_at,
      updated_at: data.config.created_at,
    },
  }));
  await read('/hr/payroll/runs', (url) => {
    const runs = where(data.payrollRuns, url, 'status', 'status');
    return { runs: runs.map(encodePayrollRunPayload), ...paged(runs.length) };
  });
  await read('/hr/payroll/runs/:id', (_url, id) => {
    const run = data.payrollRuns.find((row) => row.id === id);
    return run ? { run: encodePayrollRunPayload(run) } : null;
  });
  await read('/hr/payroll/my-runs', () => ({
    runs: myRuns().map(encodePayrollRunPayload),
    ...paged(myRuns().length),
  }));
  await read('/hr/payroll/my-runs/:id', (_url, id) => {
    const run = myRuns().find((row) => row.id === id);
    return run ? { run: encodePayrollRunPayload(run) } : null;
  });
  await read('/hr/payroll/v1/payroll', () =>
    encodeListPayrollResponse({ records: data.payrollRecords })
  );

  // Reviews and performance.
  await read('/hr/review/v1/reviews', () => encodeListReviewsResponse({ reviews: data.reviews }));
  await read('/hr/one-on-one/v1/one-on-ones', () =>
    encodeListOneOnOnesResponse({ oneOnOnes: data.oneOnOnes })
  );
  await read('/hr/performance/v1/review-cycles', () =>
    encodeListReviewCyclesResponse({
      cycles: data.reviewCycles,
      ...paged(data.reviewCycles.length),
    })
  );
  await read('/hr/performance/cycles/:id', (_url, id) => {
    const cycle = data.reviewCycles.find((row) => row.id === id);
    return cycle ? { cycle: encodeReviewCyclePayload(cycle) } : null;
  });
  await read('/hr/performance/reviews', (url) => {
    const inCycle = where(data.performanceReviews, url, 'cycle_id', 'reviewCycleId');
    const reviews = where(inCycle, url, 'status', 'status');
    return { reviews: reviews.map(encodePerformanceReviewPayload), ...paged(reviews.length) };
  });
  await read('/hr/performance/v1/goals', (url) => {
    const mine = where(data.goals, url, 'employee_id', 'employeeId');
    const goals = where(mine, url, 'review_cycle_id', 'reviewCycleId');
    return encodeListGoalsResponse({ goals, ...paged(goals.length) });
  });

  // Onboarding, training and benefits. `/hr/training` and `/hr/benefits` answer
  // what the screens read: the server has neither route today.
  await read('/hr/onboarding/v1/templates', () =>
    encodeListChecklistTemplatesResponse({
      templates: data.checklistTemplates,
      ...paged(data.checklistTemplates.length),
    })
  );
  await read('/hr/onboarding/v1/checklists', (url) => {
    const checklists = where(data.checklists, url, 'employee_id', 'employeeId');
    return encodeListEmployeeChecklistsResponse({ checklists, ...paged(checklists.length) });
  });
  await read('/hr/training/v1/courses', () =>
    encodeListTrainingCoursesResponse({ courses: data.courses })
  );
  await read('/hr/training', (url) => {
    const type = url.searchParams.get('type');
    if (type === 'progress') return data.trainingProgress;
    return type === 'offboarding' ? data.offboardingTasks : data.onboardingTasks;
  });
  await read('/hr/benefit/v1/benefits', () => encodeListBenefitsResponse({ plans: data.benefits }));
  await read('/hr/benefit/v1/benefits/enrollments/mine', () =>
    encodeListMyBenefitEnrollmentsResponse({
      enrollments: data.myBenefits,
      pagination: {
        page: 1,
        limit: 500,
        total: data.myBenefits.length,
        totalPages: 1,
        hasNext: false,
        hasPrev: false,
      },
    })
  );
  await read('/hr/benefits', () => data.benefitEnrollments);

  // Equipment and documents.
  await read('/hr/equipment/v1/requests', () =>
    encodeListEquipmentRequestsResponse({
      requests: data.equipmentRequests,
      ...paged(data.equipmentRequests.length),
    })
  );
  await read('/hr/equipment/v1/assets', () =>
    encodeListAssetsResponse({ assets: data.assets, ...paged(data.assets.length) })
  );
  await read('/hr/documents', (url) => {
    const employeeId = url.searchParams.get('employee_id');
    if (!employeeId) return data.documents;
    const documents = data.employeeDocuments.filter((row) => row.employeeId === employeeId);
    return {
      documents: documents.map(encodeEmployeeDocumentPayload),
      ...paged(documents.length),
    };
  });
  await read('/hr/documents/expiring', () => data.documents.filter((row) => !!row.expires_at));

  return data;
}
