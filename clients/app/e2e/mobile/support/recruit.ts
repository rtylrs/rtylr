import type { BrowserContext, Page } from '../../fixtures';
import type {
  Customization,
  FormField,
  RecruitCareer,
  Section,
  Submission,
} from '../../../src/modules/recruit/shared/lib/types';
import { inStatus, middayFrom, stubRead, type ReadAnswer } from './reads';
import { PORTAL_URL, stubMobileSession, type MobileLanguage } from './session';

export const RECRUIT_URL = `${PORTAL_URL}/recruit`;

/** The clock the Recruit stubs assume: a Wednesday, mid month. */
export const REC_NOW = '2026-03-11T12:00:00Z';

/** Newest first. The first has the long title and custom questions, the second is a draft. */
export const REC_CAREER_IDS = [74, 52, 66];
/** In page order, which is not id order, so a guard can tell a reorder from a sort. */
export const REC_SECTION_IDS = [31, 12, 27];
export const REC_SUBMISSION_IDS = [418, 396, 405];
export const REC_FIELD_IDS = [153, 148];
export const REC_SLUG = 'northwind';

const stamp = (offset = 0): string => middayFrom(REC_NOW, offset);

const TEXT = {
  en: {
    business: 'Northwind',
    tagline: 'Coffee people, by the port',
    about: 'We roast every Tuesday and train every barista ourselves.',
    roles: [
      'Senior Roastery Operations and Quality Control Manager, Karantina',
      'Weekend barista',
      'Delivery driver',
    ],
    departments: ['Roastery operations', 'Branches', 'Logistics'],
    location: 'Beirut, Lebanon',
    details: 'You run the roasting plan, the cupping table and the green stock.',
    requirements: 'Five years on a production roaster.',
    fields: ['Which roasting machines have you used?', 'When can you start?'],
    fieldOptions: ['Probat', 'Giesen', 'Loring'],
    startAnswer: 'From the first of April',
    candidates: ['Alexandra Papadopoulos Montgomery-Haddad', 'Karim Nassar', 'Lea Saad'],
    coverLetter:
      'I have managed a production roastery for seven years, first on a fifteen kilo machine and then on a sixty. I built the cupping routine, trained four roasters and cut green waste by a third. I would like to do the same by the port, close to home, with a team that tastes everything it ships.',
    sections: ['Why people stay', 'How we work', 'Questions we hear'],
    sectionBody: 'Free coffee, a training budget and every second Friday off.',
    perks: ['Training budget', 'Free coffee at home'],
    question: 'Do you hire without experience?',
    answer: 'Yes, for weekend shifts.',
  },
  ar: {
    business: 'رياح الشمال',
    tagline: 'أهل القهوة قرب المرفأ',
    about: 'نحمّص كل ثلاثاء وندرّب كل باريستا بأنفسنا.',
    roles: [
      'مدير أول لعمليات المحمصة ومراقبة الجودة في الكرنتينا',
      'باريستا نهاية الأسبوع',
      'سائق توصيل',
    ],
    departments: ['عمليات المحمصة', 'الفروع', 'اللوجستيات'],
    location: 'بيروت، لبنان',
    details: 'تدير خطة التحميص وطاولة التذوق ومخزون البن الأخضر.',
    requirements: 'خمس سنوات على محمصة إنتاج.',
    fields: ['ما آلات التحميص التي استخدمتها؟', 'متى يمكنك البدء؟'],
    fieldOptions: ['بروبات', 'غيسن', 'لورينغ'],
    startAnswer: 'من الأول من نيسان',
    candidates: ['ألكسندرا بابادوبولوس مونتغمري حداد', 'كريم نصار', 'ليا سعد'],
    coverLetter:
      'أدرت محمصة إنتاج سبع سنوات، بدأت على آلة سعتها خمسة عشر كيلوغرامًا ثم على آلة سعتها ستون. وضعت روتين التذوق ودربت أربعة محمصين وخفضت هدر البن الأخضر بمقدار الثلث. أود أن أفعل الأمر نفسه قرب المرفأ مع فريق يتذوق كل ما يشحنه.',
    sections: ['لماذا يبقى الناس معنا', 'كيف نعمل', 'أسئلة نسمعها'],
    sectionBody: 'قهوة مجانية وميزانية تدريب وعطلة كل ثاني يوم جمعة.',
    perks: ['ميزانية تدريب', 'قهوة مجانية في المنزل'],
    question: 'هل توظفون من دون خبرة؟',
    answer: 'نعم، لمناوبات نهاية الأسبوع.',
  },
} as const;

export function recCareer(overrides: Partial<RecruitCareer> = {}): RecruitCareer {
  return {
    id: REC_CAREER_IDS[0],
    ownerId: 1,
    slug: 'roastery-operations-manager',
    title: TEXT.en.roles[0],
    department: TEXT.en.departments[0],
    location: TEXT.en.location,
    employmentType: 'full_time',
    workMode: 'onsite',
    seniority: 'senior',
    details: TEXT.en.details,
    requirements: TEXT.en.requirements,
    salaryMin: 28000,
    salaryMax: 36000,
    salaryCurrency: 'USD',
    isPublished: true,
    isActive: true,
    createdAt: stamp(-6),
    updatedAt: stamp(-2),
    ...overrides,
  };
}

export function recCareers(language: MobileLanguage = 'en'): RecruitCareer[] {
  const { roles, departments, location, details, requirements } = TEXT[language];
  const shared = { location, details, requirements };
  return [
    recCareer({ ...shared, title: roles[0], department: departments[0] }),
    recCareer({
      ...shared,
      id: REC_CAREER_IDS[1],
      slug: 'weekend-barista',
      title: roles[1],
      department: departments[1],
      employmentType: 'part_time',
      seniority: '',
      salaryMin: 0,
      salaryMax: 0,
      isPublished: false,
      createdAt: stamp(-9),
    }),
    recCareer({
      ...shared,
      id: REC_CAREER_IDS[2],
      slug: 'delivery-driver',
      title: roles[2],
      department: departments[2],
      seniority: '',
      createdAt: stamp(-21),
    }),
  ];
}

export function recSubmission(overrides: Partial<Submission> = {}): Submission {
  return {
    id: REC_SUBMISSION_IDS[0],
    careerId: REC_CAREER_IDS[0],
    ownerId: 1,
    candidateName: TEXT.en.candidates[0],
    email: 'alexandra.papadopoulos.montgomery@example.com',
    phone: '+961 70 000 000',
    resumeUrl: 'resumes/1/74/alexandra.pdf',
    coverLetter: TEXT.en.coverLetter,
    status: 'new',
    answersJson: '',
    careerTitle: TEXT.en.roles[0],
    createdAt: stamp(-1),
    updatedAt: stamp(-1),
    ...overrides,
  };
}

/** Pass it as the letter of an Arabic workspace to see English text in an Arabic page. */
export const REC_ENGLISH_COVER_LETTER = TEXT.en.coverLetter;

export function recSubmissions(
  language: MobileLanguage = 'en',
  coverLetter: string = TEXT[language].coverLetter
): Submission[] {
  const { candidates, roles, fieldOptions, startAnswer } = TEXT[language];
  return [
    recSubmission({
      candidateName: candidates[0],
      coverLetter,
      careerTitle: roles[0],
      answersJson: JSON.stringify({
        [REC_FIELD_IDS[0]]: [fieldOptions[0], fieldOptions[2]],
        [REC_FIELD_IDS[1]]: startAnswer,
      }),
    }),
    recSubmission({
      id: REC_SUBMISSION_IDS[1],
      careerId: REC_CAREER_IDS[2],
      careerTitle: roles[2],
      candidateName: candidates[1],
      email: 'karim.nassar@example.com',
      phone: '',
      resumeUrl: '',
      coverLetter: '',
      status: 'interviewing',
      createdAt: stamp(-3),
      updatedAt: stamp(-2),
    }),
    recSubmission({
      id: REC_SUBMISSION_IDS[2],
      careerId: REC_CAREER_IDS[2],
      careerTitle: roles[2],
      candidateName: candidates[2],
      email: 'lea.saad@example.com',
      phone: '+961 3 000 000',
      resumeUrl: '',
      coverLetter: '',
      status: 'hired',
      createdAt: stamp(-12),
      updatedAt: stamp(-4),
    }),
  ];
}

export function recSections(language: MobileLanguage = 'en'): Section[] {
  const { sections, sectionBody, perks, question, answer } = TEXT[language];
  const kinds = ['perks', 'culture', 'faq'];
  const items = [perks.map((label) => ({ label })), [], [{ question, answer }]];
  return REC_SECTION_IDS.map((id, position) => ({
    id,
    ownerId: 1,
    kind: kinds[position],
    title: sections[position],
    body: position === 1 ? sectionBody : '',
    mediaUrl: '',
    itemsJson: JSON.stringify(items[position]),
    position,
    enabled: position !== 2,
    createdAt: stamp(-50 + position),
    updatedAt: stamp(-8),
  }));
}

export function recFields(language: MobileLanguage = 'en'): FormField[] {
  const { fields, fieldOptions } = TEXT[language];
  return REC_FIELD_IDS.map((id, position) => ({
    id,
    careerId: REC_CAREER_IDS[0],
    ownerId: 1,
    kind: position === 0 ? 'multi_select' : 'short_text',
    label: fields[position],
    placeholder: '',
    required: position === 0,
    optionsJson: position === 0 ? JSON.stringify(fieldOptions) : '',
    position,
    createdAt: stamp(-6),
    updatedAt: stamp(-6),
  }));
}

export interface RecruitWorkspaceOptions {
  language?: MobileLanguage;
  session?: Omit<NonNullable<Parameters<typeof stubMobileSession>[2]>, 'language'>;
  /**
   * The page clock. `null` leaves the real one running: use it when a test loads
   * a second page, where a set clock leaves entrance animations invisible for seconds.
   */
  now?: string | Date | null;
  careers?: RecruitCareer[];
  customization?: Customization | null;
  submissions?: Submission[];
  sections?: Section[];
  fields?: FormField[];
}

export type RecruitWorkspace = Required<Omit<RecruitWorkspaceOptions, 'session' | 'now'>>;

function resolve(options: RecruitWorkspaceOptions): RecruitWorkspace {
  const language = options.language ?? 'en';
  const text = TEXT[language];
  return {
    language,
    careers: options.careers ?? recCareers(language),
    customization:
      options.customization === undefined
        ? {
            id: 9,
            ownerId: 1,
            slug: REC_SLUG,
            brandName: text.business,
            tagline: text.tagline,
            aboutBlurb: text.about,
            logoUrl: '',
            primaryColor: '#1f2937',
            accentColor: '#b45309',
            bgColor: '#ffffff',
            textColor: '#111827',
            mutedTextColor: '#6b7280',
            fontPairing: '',
            heroImageUrl: '',
            faviconUrl: '',
            template: 'minimal',
            headerHtml: '',
            metaTitle: '',
            metaDescription: '',
            privacyUrl: '',
            termsUrl: '',
            gaMeasurementId: '',
            metaPixelId: '',
            requireConsent: false,
            notificationEmail: 'hiring@northwind.example',
            emailNotifications: true,
            createdAt: stamp(-50),
            updatedAt: stamp(-8),
          }
        : options.customization,
    submissions: options.submissions ?? recSubmissions(language),
    sections: options.sections ?? recSections(language),
    fields: options.fields ?? recFields(language),
  };
}

/** Recruit has no TypeSpec contract: its server structs are flat, with snake_case keys. */
const wire = (row: object): object =>
  Object.fromEntries(
    Object.entries(row).map(([key, value]) => [
      key.replace(/[A-Z]/g, (letter) => `_${letter.toLowerCase()}`),
      value,
    ])
  );

/**
 * Signs in and answers every read a Recruit screen makes. Applies the filters
 * the server applies: active roles, submission status and a role's questions. It
 * ignores `limit` and `offset` here and sends the first 100. Writes are not
 * answered. Call it before `page.goto`.
 */
export async function stubRecruitWorkspace(
  page: Page,
  context: BrowserContext,
  options: RecruitWorkspaceOptions = {}
): Promise<RecruitWorkspace> {
  const data = resolve(options);
  await stubMobileSession(page, context, { ...options.session, language: data.language });
  if (options.now !== null) await page.clock.install({ time: options.now ?? REC_NOW });

  const read = (path: string, answer: ReadAnswer): Promise<void> => stubRead(page, path, answer);

  await read('/recruit/careers', () => ({
    careers: data.careers.filter((career) => career.isActive).map(wire),
  }));
  await read('/recruit/customization', () => ({
    customization: data.customization && wire(data.customization),
  }));
  await read('/recruit/submissions', (url) => {
    const submissions = inStatus(data.submissions, url).slice(0, 100);
    return { submissions: submissions.map(wire) };
  });
  await read('/recruit/sections', () => ({ sections: data.sections.map(wire) }));
  await read('/recruit/form-fields', (url) => {
    const career = Number(url.searchParams.get('career_id'));
    return { fields: data.fields.filter((field) => field.careerId === career).map(wire) };
  });

  return data;
}
