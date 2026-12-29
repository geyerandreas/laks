import DOMPurify from 'dompurify';
import { marked } from 'marked';

export function renderPackageDescription(
  description: string,
  contentType: string | null | undefined,
): string | null {
  const type = contentType?.split(';', 1)[0]?.trim().toLowerCase();
  if (type !== 'text/markdown') return null;

  try {
    const commonMark =
      /(?:^|;)\s*variant\s*=\s*(?:"commonmark"|commonmark)\s*(?:;|$)/i.test(
        contentType ?? '',
      );
    const html = marked.parse(description, { async: false, gfm: !commonMark });
    return DOMPurify.sanitize(html, {
      FORBID_TAGS: ['style', 'img'],
      FORBID_ATTR: ['style'],
    });
  } catch {
    return null;
  }
}
