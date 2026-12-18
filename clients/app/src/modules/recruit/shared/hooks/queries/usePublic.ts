import { unwrap } from '@voxire/api';
import { useTranslation } from 'react-i18next';
import { useMutation, useQuery } from '@tanstack/react-query';
import { toast } from 'sonner';
import { rest } from '../../lib/clients';
import type { Customization, FormField, RecruitCareer, Section } from '../../lib/types';

// Public (anonymous) hooks - used by the candidate-facing pages.
// Every request is scoped by the URL slug so we don't need auth.

interface ListPublicCareersResponse {
  careers: RecruitCareer[];
  customization: Customization;
  sections: Section[];
}

export function useBusinessCareers(slug: string | undefined) {
  return useQuery({
    queryKey: ['recruit', 'public', 'careers', slug],
    enabled: !!slug,
    queryFn: () =>
      unwrap(
        rest.get<ListPublicCareersResponse>('/recruit/public/careers', {
          params: { slug },
        })
      ),
  });
}

interface GetPublicCareerResponse {
  career: RecruitCareer;
  customization: Customization;
  fields: FormField[];
}

export function usePublicCareer(slug: string | undefined, careerSlug: string | undefined) {
  return useQuery({
    queryKey: ['recruit', 'public', 'career', slug, careerSlug],
    enabled: !!slug && !!careerSlug,
    queryFn: () =>
      unwrap(
        rest.get<GetPublicCareerResponse>('/recruit/public/career', {
          params: { slug, career_slug: careerSlug },
        })
      ),
  });
}

interface SubmitApplicationBody {
  slug: string;
  careerSlug: string;
  candidateName: string;
  email: string;
  phone?: string;
  resumeUrl?: string;
  coverLetter?: string;
  // Stringified JSON object keyed by form_field_id → answer (string
  // or string[] for multi_select / boolean). The server stores this
  // opaquely and the admin decodes it for display.
  answersJson?: string;
  consented?: boolean;
}

interface SubmitApplicationResponse {
  id: number;
  message: string;
}

export function useSubmitApplication() {
  const { t } = useTranslation('recruitCommon');
  return useMutation({
    mutationFn: (body: SubmitApplicationBody) =>
      unwrap(rest.post<SubmitApplicationResponse>('/recruit/public/apply', body)),
    onError: () => toast.error(t('recruitCommon.errors.apply')),
  });
}

// Upload flow: send the resume as multipart/form-data to the Onion API,
// which validates the role and streams the bytes to object storage, then
// returns the tenant-scoped object key to send with /recruit/public/apply.

const MAX_RESUME_BYTES = 10 * 1024 * 1024;

export interface ResumeUploadResponse {
  key: string;
  maxBytes: number;
}

/**
 * uploadResume uploads the resume through the API and returns the storage
 * object key on success. Any failure throws a readable message so the form
 * can surface it inline and block submission until resolved.
 */
export async function uploadResume(args: {
  file: File;
  slug: string;
  careerSlug: string;
}): Promise<string> {
  if (args.file.size > MAX_RESUME_BYTES) {
    throw new Error(
      `File is ${(args.file.size / 1024 / 1024).toFixed(1)} MB - max is ${(
        MAX_RESUME_BYTES /
        1024 /
        1024
      ).toFixed(0)} MB`
    );
  }

  const formData = new FormData();
  formData.append('slug', args.slug);
  formData.append('career_slug', args.careerSlug);
  formData.append('file', args.file, args.file.name);

  const res = await unwrap(
    rest.post<ResumeUploadResponse>('/recruit/public/resume-upload', formData)
  );
  if (!res?.key) {
    throw new Error('Upload failed');
  }

  return res.key;
}
