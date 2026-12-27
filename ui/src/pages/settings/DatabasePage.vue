<script setup lang="ts">
import { onMounted, reactive, ref } from 'vue';
import { api } from '@/api';

type DatabaseType = 'sqlite' | 'postgres';
type SslMode =
  | 'disable'
  | 'allow'
  | 'prefer'
  | 'require'
  | 'verify-ca'
  | 'verify-full';

interface EnvOverrides {
  backend: boolean;
  path: boolean;
  host: boolean;
  port: boolean;
  database: boolean;
  user: boolean;
  password: boolean;
  sslmode: boolean;
}

type DatabaseConfigDto =
  | { type: 'sqlite'; path: string }
  | {
      type: 'postgres';
      host: string;
      port: number;
      database: string;
      user: string;
      password_set: boolean;
      sslmode: SslMode;
    };

interface DatabaseSettingsResponse {
  database: DatabaseConfigDto;
  env_overrides: EnvOverrides;
  restart_required: boolean;
}

interface TestConnectionResponse {
  success: boolean;
  message: string;
}

// Matches `LAKS_*` constants in `crates/settings/src/database.rs`; duplicated
// here only to describe which variable pins a field, not to parse/validate it.
const ENV_VAR_NAMES: Record<keyof EnvOverrides, string> = {
  backend: 'LAKS_DATABASE_TYPE',
  path: 'LAKS_SQLITE_PATH',
  host: 'LAKS_POSTGRES_HOST',
  port: 'LAKS_POSTGRES_PORT',
  database: 'LAKS_POSTGRES_DATABASE',
  user: 'LAKS_POSTGRES_USER',
  password: 'LAKS_POSTGRES_PASSWORD',
  sslmode: 'LAKS_POSTGRES_SSLMODE',
};

const backendItems = [
  { label: 'SQLite', value: 'sqlite' },
  { label: 'PostgreSQL', value: 'postgres' },
];

const sslModeItems: { label: string; value: SslMode }[] = [
  { label: 'Disable', value: 'disable' },
  { label: 'Allow', value: 'allow' },
  { label: 'Prefer', value: 'prefer' },
  { label: 'Require', value: 'require' },
  { label: 'Verify CA', value: 'verify-ca' },
  { label: 'Verify full', value: 'verify-full' },
];

const toast = useToast();

const isLoading = ref(true);
const isSaving = ref(false);
const isTesting = ref(false);
const loadError = ref('');
const testResult = ref<TestConnectionResponse | null>(null);

const backendType = ref<DatabaseType>('sqlite');
const sqlitePath = ref('');
const postgres = reactive({
  host: '',
  port: 5432,
  database: '',
  user: '',
  password: '',
  sslmode: 'prefer' as SslMode,
});
const passwordSet = ref(false);
const clearPassword = ref(false);
const envOverrides = ref<EnvOverrides>({
  backend: false,
  path: false,
  host: false,
  port: false,
  database: false,
  user: false,
  password: false,
  sslmode: false,
});
const restartRequired = ref(false);

function applyResponse(response: DatabaseSettingsResponse) {
  envOverrides.value = response.env_overrides;
  restartRequired.value = response.restart_required;
  backendType.value = response.database.type;
  if (response.database.type === 'sqlite') {
    sqlitePath.value = response.database.path;
  } else {
    postgres.host = response.database.host;
    postgres.port = response.database.port;
    postgres.database = response.database.database;
    postgres.user = response.database.user;
    postgres.sslmode = response.database.sslmode;
    passwordSet.value = response.database.password_set;
  }
  postgres.password = '';
  clearPassword.value = false;
}

function buildPayload(): Record<string, unknown> {
  if (backendType.value === 'sqlite') {
    return { type: 'sqlite', path: sqlitePath.value.trim() };
  }

  const payload: Record<string, unknown> = {
    type: 'postgres',
    host: postgres.host.trim(),
    port: postgres.port,
    database: postgres.database.trim(),
    user: postgres.user.trim(),
    sslmode: postgres.sslmode,
  };
  // Omitting `password` entirely keeps whatever is already stored; an empty
  // string explicitly clears it; a non-empty value replaces it.
  if (clearPassword.value) {
    payload.password = '';
  } else if (postgres.password) {
    payload.password = postgres.password;
  }
  return payload;
}

function getErrorMessage(error: unknown, fallback: string): string {
  if (typeof error === 'object' && error !== null) {
    const data = (error as { data?: { detail?: string } }).data;
    if (data?.detail) return data.detail;

    const status = (error as { status?: number }).status;
    if (status === 403) return 'Administrator access required.';
    if (status === 401) return 'You must be signed in.';
  }
  return fallback;
}

async function loadSettings() {
  isLoading.value = true;
  loadError.value = '';

  try {
    const response = await api<DatabaseSettingsResponse>(
      '/api/v1/settings/database',
    );
    applyResponse(response);
  } catch (error: unknown) {
    loadError.value = getErrorMessage(
      error,
      'Unable to load database settings. Please try again.',
    );
  } finally {
    isLoading.value = false;
  }
}

async function saveSettings() {
  isSaving.value = true;
  testResult.value = null;

  try {
    const response = await api<DatabaseSettingsResponse>(
      '/api/v1/settings/database',
      { method: 'PUT', body: buildPayload() },
    );
    applyResponse(response);
    toast.add({
      title: 'Database settings saved',
      description: response.restart_required
        ? 'Restart the server for this change to take effect.'
        : 'The change matches what is currently running.',
      color: response.restart_required ? 'warning' : 'success',
    });
  } catch (error: unknown) {
    toast.add({
      title: 'Failed to save database settings',
      description: getErrorMessage(
        error,
        'An error occurred while saving the database settings.',
      ),
      color: 'error',
    });
  } finally {
    isSaving.value = false;
  }
}

async function testConnection() {
  isTesting.value = true;
  testResult.value = null;

  try {
    testResult.value = await api<TestConnectionResponse>(
      '/api/v1/settings/database/test-connection',
      { method: 'POST', body: buildPayload() },
    );
  } catch (error: unknown) {
    testResult.value = {
      success: false,
      message: getErrorMessage(error, 'Unable to test this connection.'),
    };
  } finally {
    isTesting.value = false;
  }
}

onMounted(loadSettings);
</script>

<template>
  <div class="space-y-6">
    <UEmpty
      v-if="isLoading"
      icon="i-lucide-database"
      loading
      loading-icon="i-lucide-loader"
      title="Loading database settings"
    />

    <UAlert
      v-if="loadError"
      color="error"
      variant="subtle"
      icon="i-lucide-circle-alert"
      title="Failed to load database settings"
      :description="loadError"
    />

    <template v-if="!isLoading && !loadError">
      <div>
        <h2 class="text-2xl font-bold tracking-tight text-highlighted">
          Database
        </h2>
        <p class="text-muted">
          Configure which database backend laks connects to.
        </p>
      </div>

      <UAlert
        v-if="restartRequired"
        color="warning"
        variant="subtle"
        icon="i-lucide-triangle-alert"
        title="Restart required"
        description="These settings have been saved, but the server must be restarted before they take effect."
      />

      <UCard>
        <template #header>
          <h3 class="font-semibold text-highlighted">Connection</h3>
          <p class="text-sm text-muted">
            Switch between a local SQLite file and a PostgreSQL server.
          </p>
        </template>

        <form class="space-y-4" @submit.prevent="saveSettings">
          <UFormField label="Backend">
            <USelect
              v-model="backendType"
              :items="backendItems"
              value-key="value"
              :disabled="envOverrides.backend"
              class="w-full"
            />
            <template v-if="envOverrides.backend" #hint>
              <UBadge color="neutral" variant="subtle" size="sm">
                Pinned by {{ ENV_VAR_NAMES.backend }}
              </UBadge>
            </template>
          </UFormField>

          <template v-if="backendType === 'sqlite'">
            <UFormField label="Database file path" required>
              <UInput
                v-model="sqlitePath"
                class="w-full"
                placeholder="./.laks/laks.sqlite"
                :disabled="envOverrides.path"
              />
              <template v-if="envOverrides.path" #hint>
                <UBadge color="neutral" variant="subtle" size="sm">
                  Pinned by {{ ENV_VAR_NAMES.path }}
                </UBadge>
              </template>
            </UFormField>
          </template>

          <template v-else>
            <div class="grid gap-4 sm:grid-cols-2">
              <UFormField label="Host" required>
                <UInput
                  v-model="postgres.host"
                  class="w-full"
                  :disabled="envOverrides.host"
                />
                <template v-if="envOverrides.host" #hint>
                  <UBadge color="neutral" variant="subtle" size="sm">
                    Pinned by {{ ENV_VAR_NAMES.host }}
                  </UBadge>
                </template>
              </UFormField>
              <UFormField label="Port" required>
                <UInputNumber
                  v-model="postgres.port"
                  class="w-full"
                  :min="1"
                  :max="65535"
                  :disabled="envOverrides.port"
                />
                <template v-if="envOverrides.port" #hint>
                  <UBadge color="neutral" variant="subtle" size="sm">
                    Pinned by {{ ENV_VAR_NAMES.port }}
                  </UBadge>
                </template>
              </UFormField>
              <UFormField label="Database name" required>
                <UInput
                  v-model="postgres.database"
                  class="w-full"
                  :disabled="envOverrides.database"
                />
                <template v-if="envOverrides.database" #hint>
                  <UBadge color="neutral" variant="subtle" size="sm">
                    Pinned by {{ ENV_VAR_NAMES.database }}
                  </UBadge>
                </template>
              </UFormField>
              <UFormField label="User" required>
                <UInput
                  v-model="postgres.user"
                  class="w-full"
                  :disabled="envOverrides.user"
                />
                <template v-if="envOverrides.user" #hint>
                  <UBadge color="neutral" variant="subtle" size="sm">
                    Pinned by {{ ENV_VAR_NAMES.user }}
                  </UBadge>
                </template>
              </UFormField>
              <UFormField label="SSL mode" required>
                <USelect
                  v-model="postgres.sslmode"
                  :items="sslModeItems"
                  value-key="value"
                  class="w-full"
                  :disabled="envOverrides.sslmode"
                />
                <template v-if="envOverrides.sslmode" #hint>
                  <UBadge color="neutral" variant="subtle" size="sm">
                    Pinned by {{ ENV_VAR_NAMES.sslmode }}
                  </UBadge>
                </template>
              </UFormField>
              <UFormField label="Password">
                <UInput
                  v-model="postgres.password"
                  class="w-full"
                  type="password"
                  autocomplete="new-password"
                  :disabled="clearPassword || envOverrides.password"
                  :placeholder="
                    passwordSet
                      ? 'Leave blank to keep the stored password'
                      : 'No password stored'
                  "
                />
                <template #hint>
                  <UBadge
                    v-if="envOverrides.password"
                    color="neutral"
                    variant="subtle"
                    size="sm"
                  >
                    Pinned by {{ ENV_VAR_NAMES.password }}
                  </UBadge>
                </template>
                <UCheckbox
                  v-if="passwordSet"
                  v-model="clearPassword"
                  label="Clear the stored password"
                  class="mt-2"
                  :disabled="envOverrides.password"
                />
              </UFormField>
            </div>
          </template>

          <UAlert
            v-if="testResult"
            :color="testResult.success ? 'success' : 'error'"
            variant="subtle"
            :icon="
              testResult.success
                ? 'i-lucide-circle-check'
                : 'i-lucide-circle-alert'
            "
            :title="
              testResult.success ? 'Connection succeeded' : 'Connection failed'
            "
            :description="testResult.message"
          />

          <div class="flex justify-end gap-3 pt-2">
            <UButton
              label="Test connection"
              color="neutral"
              variant="soft"
              type="button"
              :loading="isTesting"
              @click="testConnection"
            />
            <UButton label="Save changes" :loading="isSaving" type="submit" />
          </div>
        </form>
      </UCard>
    </template>
  </div>
</template>
