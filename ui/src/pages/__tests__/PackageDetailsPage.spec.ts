import { flushPromises, mount, RouterLinkStub } from '@vue/test-utils';
import { nextTick } from 'vue';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const { api, packageDetails, route, replace } = vi.hoisted(() => ({
  api: vi.fn(),
  packageDetails: vi.fn(),
  route: {
    params: { name: 'demo-package' },
    query: {} as Record<string, string>,
  },
  replace: vi.fn(),
}));
vi.mock('@/api', () => ({ api, apiBase: '' }));
vi.mock('@/composables/usePackages', () => ({ packageDetails }));
vi.mock('vue-router', () => ({
  useRoute: () => route,
  useRouter: () => ({ replace }),
}));

import PackageDetailsPage from '../PackageDetailsPage.vue';

const fileDetails = {
  files: [
    {
      filename: 'demo_package-1.0.0-py3-none-any.whl',
      url: 'https://files.example.test/demo_package-1.0.0-py3-none-any.whl',
      hashes: { sha256: 'wheel-sha256-value' },
      'requires-python': '>=3.9',
    },
    {
      filename: 'demo_package-2.0.0-py3-none-any.whl',
      url: 'https://files.example.test/demo_package-2.0.0-py3-none-any.whl',
      hashes: { sha256: 'release-sha256-value' },
      'requires-python': '>=3.10',
      yanked: 'contains a regression',
    },
  ],
};

const packageMetadata = {
  project_name: 'demo-package',
  files: [
    {
      filename: 'demo_package-1.0.0-py3-none-any.whl',
      metadata: {
        version: '1.0.0',
        summary: 'A useful demo package',
        description: 'First release README text.',
        author: 'A. Developer',
        maintainer: 'Package Maintainers',
        project_urls: ['Documentation, https://docs.example.test/demo'],
        keywords: 'demo, utilities',
        classifiers: ['Programming Language :: Python :: 3'],
        license: 'MIT',
        requires_python: '>=3.9',
        requires_dist: [
          'requests>=2.30',
          'typing-extensions; python_version < "3.11"',
        ],
      },
    },
    {
      filename: 'demo_package-2.0.0-py3-none-any.whl',
      metadata: {
        version: '2.0.0',
        summary: 'A useful demo package',
        description: 'Current release README text.',
        author: 'A. Developer',
        maintainer: 'Package Maintainers',
        project_urls: ['Documentation, https://docs.example.test/demo'],
        keywords: 'demo, utilities',
        classifiers: ['Programming Language :: Python :: 3'],
        license: 'MIT',
        requires_python: '>=3.10',
        requires_dist: ['requests>=2.30'],
        provides_extras: ['docs'],
        requires_external: ['libmagic'],
      },
    },
  ],
};

const warehouseMetadata = {
  releases: {
    '1.0.0': [
      {
        filename: fileDetails.files[0]!.filename,
        packagetype: 'bdist_wheel',
        size: 1024,
        upload_time_iso_8601: '2024-01-01T12:00:00Z',
      },
    ],
    '2.0.0': [
      {
        filename: fileDetails.files[1]!.filename,
        packagetype: 'bdist_wheel',
        size: 2048,
        upload_time_iso_8601: '2025-01-01T12:00:00Z',
      },
    ],
  },
};

async function mountPage() {
  const wrapper = mount(PackageDetailsPage, {
    global: { stubs: { RouterLink: RouterLinkStub } },
  });
  await flushPromises();
  await nextTick();
  return wrapper;
}

async function openFilesTab(wrapper: Awaited<ReturnType<typeof mountPage>>) {
  const tab = wrapper
    .findAll('[role="tab"]')
    .find((item) => item.text().includes('Distribution files'));
  expect(tab).toBeDefined();
  await tab!.trigger('mousedown', { button: 0 });
}

describe('package details', () => {
  beforeEach(() => {
    route.params.name = 'demo-package';
    route.query = {};
    replace.mockReset();
    packageDetails.mockResolvedValue(packageMetadata);
    api.mockImplementation((url: string) => {
      if (url === '/api/v1/registry/') {
        return Promise.resolve({ projects: [{ name: 'Requests' }] });
      }
      return Promise.resolve(
        url.endsWith('/json') ? warehouseMetadata : fileDetails,
      );
    });
  });

  it('shows release metadata, README content, and direct dependencies', async () => {
    const wrapper = await mountPage();
    const text = wrapper.text();

    expect(text).toContain('A useful demo package');
    expect(text).toContain('Current release README text.');
    expect(text).toContain('A. Developer');
    expect(text).toContain('Package Maintainers');
    expect(text).toContain('MIT');
    expect(text).toContain('>=3.10');
    expect(text).toContain('requests>=2.30');
    expect(text).toContain('Optional extras');
    expect(text).toContain('libmagic');
    expect(text).toContain('demo');
    expect(text).not.toContain('Release history');
    expect(text).toContain('Programming Language :: Python :: 3');
    expect(
      wrapper.find('a[href="https://docs.example.test/demo"]').exists(),
    ).toBe(true);
    expect(
      wrapper
        .findAllComponents(RouterLinkStub)
        .some((link) =>
          String(link.props('to')).includes('/package/requests/details'),
        ),
    ).toBe(true);
  });

  it('lists release files, selects another version, and uses the API file URL', async () => {
    const wrapper = await mountPage();
    expect(wrapper.text()).toContain('Current release README text.');
    expect(wrapper.text()).not.toContain('demo_package-2.0.0-py3-none-any.whl');
    await openFilesTab(wrapper);
    expect(wrapper.text()).not.toContain('Current release README text.');
    const versionSelect = wrapper.find('#package-version');

    expect(versionSelect.exists()).toBe(true);
    expect(
      wrapper
        .get('[aria-labelledby="metadata-heading"]')
        .find('#package-version')
        .exists(),
    ).toBe(true);
    expect(wrapper.text()).toContain('demo_package-2.0.0-py3-none-any.whl');
    expect(
      wrapper
        .find(
          'a[href="https://files.example.test/demo_package-2.0.0-py3-none-any.whl"]',
        )
        .exists(),
    ).toBe(true);
    expect(wrapper.text()).toContain('release-sha256-value');
    expect(wrapper.text()).toContain('Yanked: contains a regression');
    expect(wrapper.text()).toContain('Archive size: 2.0 KiB');

    await versionSelect.trigger('click');
    await nextTick();
    const oldVersion = Array.from(
      document.body.querySelectorAll('[role="option"]'),
    ).find((option) => option.textContent?.trim() === '1.0.0');
    expect(oldVersion).toBeDefined();
    oldVersion!.dispatchEvent(new MouseEvent('click', { bubbles: true }));
    await wrapper.vm.$nextTick();

    expect(replace).toHaveBeenCalledWith({ query: { version: '1.0.0' } });
    expect(wrapper.text()).toContain('demo_package-1.0.0-py3-none-any.whl');
    expect(wrapper.text()).not.toContain('demo_package-2.0.0-py3-none-any.whl');
    expect(wrapper.text()).toContain('wheel-sha256-value');

    const overviewTab = wrapper
      .findAll('[role="tab"]')
      .find((item) => item.text().includes('Overview'));
    expect(overviewTab).toBeDefined();
    await overviewTab!.trigger('keydown', { key: 'Enter' });
    expect(overviewTab!.attributes('aria-selected')).toBe('true');
    expect(wrapper.text()).toContain('First release README text.');
    expect(wrapper.text()).not.toContain('demo_package-1.0.0-py3-none-any.whl');
  });

  it('sorts PEP 440 versions, respects the linked version, and builds versioned install commands', async () => {
    route.query = { version: '1.0.0' };
    packageDetails.mockResolvedValue({
      ...packageMetadata,
      files: [
        ...packageMetadata.files,
        { filename: 'prerelease.whl', metadata: { version: '10.0rc1' } },
        { filename: 'release.whl', metadata: { version: '9.0' } },
        { filename: 'newer.whl', metadata: { version: '10.0' } },
      ],
    });
    const wrapper = await mountPage();
    expect(wrapper.text()).toContain("'demo-package==1.0.0'");
    expect(wrapper.text()).toContain('/api/v1/registry/');
    const selector = wrapper.findComponent({ name: 'SelectMenu' });
    expect(selector.props('items')).toEqual([
      '10.0',
      '10.0rc1',
      '9.0',
      '2.0.0',
      '1.0.0',
    ]);
    await openFilesTab(wrapper);
    expect(wrapper.text()).toContain('Archive size: 1.0 KiB');
  });

  it('shows package details even when release file metadata fails', async () => {
    api.mockImplementation((url: string) =>
      url.endsWith('/json')
        ? Promise.reject(new Error('unavailable'))
        : Promise.resolve(fileDetails),
    );
    const wrapper = await mountPage();
    expect(wrapper.text()).toContain('Current release README text.');
    await openFilesTab(wrapper);
    expect(wrapper.text()).toContain(
      'Upload dates and file details are unavailable.',
    );
  });

  it('renders a description safely without a source toggle', async () => {
    packageDetails.mockResolvedValue({
      ...packageMetadata,
      files: [
        {
          ...packageMetadata.files[1],
          metadata: {
            ...packageMetadata.files[1]!.metadata,
            description: '# Heading\n\n<script>alert(1)</script>',
            description_content_type: 'text/markdown',
          },
        },
      ],
    });
    const wrapper = await mountPage();
    expect(wrapper.find('.package-description h1').text()).toBe('Heading');
    expect(wrapper.find('.package-description script').exists()).toBe(false);
    expect(wrapper.text()).not.toContain('Show source');
  });

  it('copies a selected release install command', async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, 'clipboard', {
      configurable: true,
      value: { writeText },
    });
    const wrapper = await mountPage();
    await wrapper
      .get('button[aria-label="Copy install command"]')
      .trigger('click');
    expect(writeText).toHaveBeenCalledWith(
      expect.stringContaining("'demo-package==2.0.0'"),
    );
  });

  it('shows pip and uv install commands for the selected release', async () => {
    const wrapper = await mountPage();
    const tabs = wrapper.findAll('[role="tab"]');
    const pipTab = tabs.find((tab) => tab.text() === 'pip');
    const uvTab = tabs.find((tab) => tab.text() === 'uv');

    expect(pipTab?.attributes('aria-selected')).toBe('true');
    expect(wrapper.get('pre[role="tabpanel"]').text()).toContain(
      `python -m pip install --index-url '${window.location.origin}/api/v1/registry/' 'demo-package==2.0.0'`,
    );

    expect(uvTab).toBeDefined();
    await pipTab?.trigger('keydown', { key: 'ArrowRight' });
    expect(uvTab?.attributes('aria-selected')).toBe('true');
    expect(wrapper.get('pre[role="tabpanel"]').text()).toContain(
      `uv pip install --index-url '${window.location.origin}/api/v1/registry/' 'demo-package==2.0.0'`,
    );

    const versionSelect = wrapper.find('#package-version');
    await versionSelect.trigger('click');
    await nextTick();
    const oldVersion = Array.from(
      document.body.querySelectorAll('[role="option"]'),
    ).find((option) => option.textContent?.trim() === '1.0.0');
    expect(oldVersion).toBeDefined();
    oldVersion!.dispatchEvent(new MouseEvent('click', { bubbles: true }));
    await wrapper.vm.$nextTick();

    expect(wrapper.get('pre[role="tabpanel"]').text()).toContain(
      `uv pip install --index-url '${window.location.origin}/api/v1/registry/' 'demo-package==1.0.0'`,
    );
  });

  it('copies the active install command and reports clipboard failures', async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, 'clipboard', {
      configurable: true,
      value: { writeText },
    });

    const wrapper = await mountPage();
    const copyButton = wrapper.find(
      'button[aria-label="Copy install command"]',
    );

    await copyButton.trigger('click');
    expect(writeText).toHaveBeenCalledWith(
      expect.stringContaining("'demo-package==2.0.0'"),
    );
    expect(
      wrapper.find('button[aria-label="Install command copied"]').text(),
    ).toContain('Copied');

    writeText.mockRejectedValueOnce(new Error('Clipboard unavailable'));
    await wrapper
      .find('button[aria-label="Install command copied"]')
      .trigger('click');

    expect(wrapper.find('[role="alert"]').text()).toContain(
      'Select and copy it manually.',
    );
  });

  it('copies a release file SHA-256 digest when its copy action is used', async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, 'clipboard', {
      configurable: true,
      value: { writeText },
    });

    const wrapper = await mountPage();
    await openFilesTab(wrapper);
    const copyButton = wrapper.get(
      'button[aria-label="Copy SHA256 for demo_package-2.0.0-py3-none-any.whl"]',
    );
    await copyButton.trigger('click');
    expect(writeText).toHaveBeenCalledWith('release-sha256-value');
  });
});
