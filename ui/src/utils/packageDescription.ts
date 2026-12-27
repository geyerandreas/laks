import DOMPurify from 'dompurify';
import { marked } from 'marked';

export function renderPackageDescription(
  description: string,
  contentType: string | null | undefined,
): string | null {
  const type = contentType?.split(';', 1)[0]?.trim().toLowerCase();
  if (type !== 'text/markdown') return null;

  try {
    const html = marked.parse(description, { async: false });
    return DOMPurify.sanitize(html, {
      FORBID_TAGS: ['style', 'img'],
    });
  } catch {
    return null;
  }
}
