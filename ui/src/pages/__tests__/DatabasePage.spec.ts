import { flushPromises, mount } from '@vue/test-utils';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const api = vi.hoisted(() => vi.fn());
vi.mock('@/api', () => ({ api, apiBase: '' }));

import DatabasePage from '../settings/DatabasePage.vue';

const sqliteResponse = {
  database: { type: 'sqlite', path: './.laks/laks.sqlite' },
  env_overrides: {
    backend: false,
    path: false,
    host: false,
    port: false,
    database: false,
    user: false,
    password: false,
    sslmode: false,
  },
  restart_required: false,
};

const postgresResponse = {
  database: {
    type: 'postgres',
    host: 'db.example.com',
    port: 5432,
    database: 'laks',
    user: 'laks',
    password_set: true,
    sslmode: 'prefer',
  },
  env_overrides: {
    backend: false,
    path: false,
    host: true,
    port: false,
    database: false,
    user: false,
    password: false,
    sslmode: false,
  },
  restart_required: false,
};

describe('DatabasePage', () => {
  beforeEach(() => {
    api.mockReset();
  });

  it('loads and displays the current sqlite configuration', async () => {
    api.mockResolvedValue(sqliteResponse);
    const wrapper = mount(DatabasePage);
    await flushPromises();

    expect(api).toHaveBeenCalledWith('/api/v1/settings/database');
    expect(
      wrapper.find<HTMLInputElement>('input[placeholder="./.laks/laks.sqlite"]')
        .element.value,
    ).toBe('./.laks/laks.sqlite');
    expect(wrapper.text()).not.toContain('Restart required');
  });

  it('shows an environment-override badge for a pinned field', async () => {
    api.mockResolvedValue(postgresResponse);
    const wrapper = mount(DatabasePage);
    await flushPromises();

    expect(wrapper.text()).toContain('Pinned by LAKS_POSTGRES_HOST');
  });

  it('saves sqlite changes and reports that a restart is required', async () => {
    api.mockResolvedValueOnce(sqliteResponse).mockResolvedValueOnce({
      ...sqliteResponse,
      database: { type: 'sqlite', path: '/tmp/new.sqlite' },
      restart_required: true,
    });
    const wrapper = mount(DatabasePage);
    await flushPromises();

    await wrapper
      .find<HTMLInputElement>('input[placeholder="./.laks/laks.sqlite"]')
      .setValue('/tmp/new.sqlite');
    await wrapper.get('form').trigger('submit');
    await flushPromises();

    expect(api).toHaveBeenLastCalledWith('/api/v1/settings/database', {
      method: 'PUT',
      body: { type: 'sqlite', path: '/tmp/new.sqlite' },
    });
    expect(wrapper.text()).toContain('Restart required');
  });

  it('keeps the stored postgres password unless cleared, and sends an empty value when cleared', async () => {
    api.mockResolvedValue(postgresResponse);
    const wrapper = mount(DatabasePage);
    await flushPromises();

    // Saving without touching the password field keeps the stored password.
    api.mockResolvedValueOnce(postgresResponse);
    await wrapper.get('form').trigger('submit');
    await flushPromises();
    let lastCall = api.mock.calls[api.mock.calls.length - 1];
    expect(lastCall?.[1].body.password).toBeUndefined();

    // Checking "clear the stored password" explicitly clears it.
    const clearCheckbox = wrapper.find('[role="checkbox"]');
    expect(clearCheckbox.exists()).toBe(true);
    await clearCheckbox.trigger('click');
    api.mockResolvedValueOnce(postgresResponse);
    await wrapper.get('form').trigger('submit');
    await flushPromises();
    lastCall = api.mock.calls[api.mock.calls.length - 1];
    expect(lastCall?.[1].body.password).toBe('');
  });
});
