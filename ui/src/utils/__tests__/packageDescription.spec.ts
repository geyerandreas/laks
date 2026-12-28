import { describe, expect, it } from 'vitest';
import { renderPackageDescription } from '../packageDescription';

describe('package descriptions', () => {
  it('renders Markdown while removing active and tracking content', () => {
    const html = renderPackageDescription(
      '# Hello\n\n<script>alert(1)</script><img src="https://example.test/track" onerror="alert(1)">\n\n[bad](javascript:alert(1))',
      'text/markdown; charset=UTF-8',
    );
    expect(html).toContain('<h1');
    expect(html).toContain('Hello');
    expect(html).not.toContain('<script');
    expect(html).not.toContain('<img');
    expect(html).not.toContain('javascript:');
  });

  it('leaves reStructuredText and unknown formats as plain text', () => {
    expect(renderPackageDescription('**text**', 'text/x-rst')).toBeNull();
    expect(renderPackageDescription('**text**', null)).toBeNull();
    expect(renderPackageDescription('Plain text', 'text/plain')).toBeNull();
  });

  it('respects normalized Markdown variants', () => {
    const description = '~~removed~~';
    expect(
      renderPackageDescription(
        description,
        'text/markdown; charset=UTF-8; variant=GFM',
      ),
    ).toContain('<del>removed</del>');
    expect(
      renderPackageDescription(
        description,
        'text/markdown; charset=UTF-8; variant=CommonMark',
      ),
    ).toContain('~~removed~~');
    expect(renderPackageDescription(description, 'text/markdown')).toContain(
      '<del>removed</del>',
    );
  });
});
