import { beforeEach, describe, expect, it, vi } from 'vitest';
import { err, ok } from '@voxire/api';

const { restPost } = vi.hoisted(() => ({
  restPost: vi.fn(),
}));

vi.mock('../../lib/clients', () => ({
  rest: {
    get: vi.fn(),
    post: restPost,
  },
}));

import { uploadResume } from './usePublic';

describe('uploadResume', () => {
  beforeEach(() => {
    restPost.mockReset();
  });

  it('posts multipart FormData to /recruit/public/resume-upload and returns the storage key', async () => {
    restPost.mockResolvedValue(ok({ key: 'resumes/1/7/uuid-cv.pdf', maxBytes: 10 * 1024 * 1024 }));

    const file = new File(['%PDF-1.7'], 'cv.pdf', { type: 'application/pdf' });
    const key = await uploadResume({ file, slug: 'two-shots', careerSlug: 'barista' });

    expect(key).toBe('resumes/1/7/uuid-cv.pdf');
    expect(restPost).toHaveBeenCalledTimes(1);
    const [path, body] = restPost.mock.calls[0];
    expect(path).toBe('/recruit/public/resume-upload');
    expect(body).toBeInstanceOf(FormData);
    expect((body as FormData).get('slug')).toBe('two-shots');
    expect((body as FormData).get('career_slug')).toBe('barista');
    expect((body as FormData).get('file')).toBeInstanceOf(File);
  });

  it('rejects files larger than 10 MB before sending a request', async () => {
    const huge = new File([new Uint8Array(10 * 1024 * 1024 + 1)], 'huge.pdf', {
      type: 'application/pdf',
    });

    await expect(
      uploadResume({ file: huge, slug: 'two-shots', careerSlug: 'barista' })
    ).rejects.toThrow(/max is 10 MB/i);
    expect(restPost).not.toHaveBeenCalled();
  });

  it('throws when the API rejects the upload', async () => {
    restPost.mockResolvedValue(err(new Error('Only PDF or Word resumes are accepted')));

    const file = new File(['%PDF-1.7'], 'cv.pdf', { type: 'application/pdf' });
    await expect(uploadResume({ file, slug: 'two-shots', careerSlug: 'barista' })).rejects.toThrow(
      'Only PDF or Word resumes are accepted'
    );
  });
});
