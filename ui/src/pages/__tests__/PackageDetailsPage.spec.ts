import { mount } from '@vue/test-utils';
import { nextTick } from 'vue';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const { api, packageDetails, route } = vi.hoisted(() => ({
  api: vi.fn(),
  packageDetails: vi.fn(),
  route: { params: { name: 'demo-package' } },
}));
vi.mock('@/api', () => ({ api, apiBase: '' }));
vi.mock('@/composables/usePackages', () => ({ packageDetails }));
vi.mock('vue-router', () => ({
  useRoute: () => route,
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
      },
    },
  ],
};

async function mountPage() {
  const wrapper = mount(PackageDetailsPage);
  await Promise.resolve();
  await nextTick();
  return wrapper;
}

describe('package details', () => {
  beforeEach(() => {
    route.params.name = 'demo-package';
    packageDetails.mockResolvedValue(packageMetadata);
    api.mockResolvedValue(fileDetails);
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
    expect(text).toContain('demo');
    expect(text).toContain('Yanked: contains a regression');
    expect(text).toContain('Programming Language :: Python :: 3');
    expect(
      wrapper.find('a[href="https://docs.example.test/demo"]').exists(),
    ).toBe(true);
  });

  it('lists release files, selects another version, and uses the API file URL', async () => {
    const wrapper = await mountPage();
    const versionSelect = wrapper.find('#package-version');

    expect(versionSelect.exists()).toBe(true);
    expect(wrapper.text()).toContain('demo_package-2.0.0-py3-none-any.whl');
    expect(
      wrapper
        .find(
          'a[href="https://files.example.test/demo_package-2.0.0-py3-none-any.whl"]',
        )
        .exists(),
    ).toBe(true);
    expect(wrapper.text()).toContain('release-sha256-value');

    await versionSelect.trigger('click');
    await nextTick();
    const oldVersion = Array.from(
      document.body.querySelectorAll('[role="option"]'),
    ).find((option) => option.textContent?.trim() === '1.0.0');
    expect(oldVersion).toBeDefined();
    oldVersion!.dispatchEvent(new MouseEvent('click', { bubbles: true }));
    await wrapper.vm.$nextTick();

    expect(wrapper.text()).toContain('demo_package-1.0.0-py3-none-any.whl');
    expect(wrapper.text()).not.toContain('demo_package-2.0.0-py3-none-any.whl');
    expect(wrapper.text()).toContain('wheel-sha256-value');
  });

  it('shows pip and uv install commands for the selected release', async () => {
    const wrapper = await mountPage();
    const tabs = wrapper.findAll('[role="tab"]');
    const pipTab = tabs.find((tab) => tab.text() === 'pip');
    const uvTab = tabs.find((tab) => tab.text() === 'uv');

    expect(pipTab?.attributes('aria-selected')).toBe('true');
    expect(wrapper.find('[role="tabpanel"]').text()).toBe(
      'pip install demo-package==2.0.0',
    );

    expect(uvTab).toBeDefined();
    await pipTab?.trigger('keydown', { key: 'ArrowRight' });
    expect(uvTab?.attributes('aria-selected')).toBe('true');
    expect(wrapper.find('[role="tabpanel"]').text()).toBe(
      'uv add demo-package==2.0.0',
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

    expect(wrapper.find('[role="tabpanel"]').text()).toBe(
      'uv add demo-package==1.0.0',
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
    expect(writeText).toHaveBeenCalledWith('pip install demo-package==2.0.0');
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
    const copyButton = wrapper.find(
      'button[aria-label="Copy SHA256 for demo_package-2.0.0-py3-none-any.whl"]',
    );

    expect(copyButton).toBeDefined();
    await copyButton!.trigger('click');
    expect(writeText).toHaveBeenCalledWith('release-sha256-value');
  });
});
