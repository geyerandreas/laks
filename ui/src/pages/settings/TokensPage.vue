<script setup lang="ts">
import type { TableColumn } from '@nuxt/ui';
import { computed, onMounted, reactive, ref } from 'vue';
import { api } from '@/api';
import { usePackageList } from '@/composables/usePackages';

interface ApiToken {
  id: string;
  name: string;
  tokenPrefix: string;
  scopes: string[];
  allowedPackages: string[] | null;
  expiresAt: string | null;
  lastUsedAt: string | null;
  createdAt: string;
}

interface TokenForm {
  name: string;
  expiresInDays: string;
  read: boolean;
  publish: boolean;
  allowedPackages: string[];
}

const columns: TableColumn<ApiToken>[] = [
  { accessorKey: 'name', header: 'Name' },
  { accessorKey: 'tokenPrefix', header: 'Prefix' },
  { id: 'scopes', header: 'Scopes' },
  { id: 'lastUsedAt', header: 'Last used' },
  { id: 'expiresAt', header: 'Expires' },
  { id: 'actions', header: '' },
];

const expirationItems = [
  { label: '30 days', value: '30' },
  { label: '90 days', value: '90' },
  { label: '1 year', value: '365' },
  { label: 'Never', value: 'never' },
];

const toast = useToast();
const {
  data: packageData,
  isFetching: isLoadingPackages,
  error: packageError,
} = usePackageList();
const packageItems = computed(() =>
  Array.isArray(packageData.value?.projects)
    ? packageData.value.projects.map((pkg) => pkg.name)
    : [],
);
const tokens = ref<ApiToken[]>([]);
const isLoading = ref(true);
const isSaving = ref(false);
const isRevoking = ref(false);
const isCreateModalOpen = ref(false);
const isRevealModalOpen = ref(false);
const isRevokeModalOpen = ref(false);
const tokenToRevoke = ref<ApiToken | null>(null);
const createdToken = ref('');
const errorMessage = ref('');
const form = reactive<TokenForm>({
  name: '',
  expiresInDays: '90',
  read: true,
  publish: true,
  allowedPackages: [],
});

async function loadTokens() {
  isLoading.value = true;
  errorMessage.value = '';
  try {
    tokens.value = await api<ApiToken[]>('/api/v1/tokens');
  } catch {
    errorMessage.value = 'Unable to load API tokens. Please try again.';
  } finally {
    isLoading.value = false;
  }
}

function openCreateModal() {
  form.name = '';
  form.expiresInDays = '90';
  form.read = true;
  form.publish = true;
  form.allowedPackages = [];
  errorMessage.value = '';
  isCreateModalOpen.value = true;
}

async function createToken() {
  errorMessage.value = '';
  const name = form.name.trim();
  const scopes = [
    ...(form.read ? ['packages:read'] : []),
    ...(form.publish ? ['packages:publish'] : []),
  ];
  if (!name) {
    errorMessage.value = 'Enter a name for this token.';
    return;
  }
  if (!scopes.length) {
    errorMessage.value = 'Select at least one permission.';
    return;
  }

  isSaving.value = true;
  try {
    const response = await api<ApiToken & { token: string }>('/api/v1/tokens', {
      method: 'POST',
      body: {
        name,
        expiresInDays:
          form.expiresInDays === 'never' ? null : Number(form.expiresInDays),
        scopes,
        allowedPackages: form.allowedPackages.length
          ? form.allowedPackages
          : null,
      },
    });
    createdToken.value = response.token;
    isCreateModalOpen.value = false;
    isRevealModalOpen.value = true;
    await loadTokens();
  } catch {
    errorMessage.value =
      'Unable to create this token. Check its details and try again.';
  } finally {
    isSaving.value = false;
  }
}

async function copyToken() {
  try {
    await navigator.clipboard.writeText(createdToken.value);
    toast.add({
      title: 'Token copied',
      description: 'Store it in a secure place; it will not be shown again.',
      color: 'success',
    });
  } catch {
    toast.add({
      title: 'Could not copy token',
      description: 'Select and copy the token manually.',
      color: 'error',
    });
  }
}

function openRevokeModal(token: ApiToken) {
  tokenToRevoke.value = token;
  errorMessage.value = '';
  isRevokeModalOpen.value = true;
}

async function revokeToken() {
  if (!tokenToRevoke.value) return;
  isRevoking.value = true;
  errorMessage.value = '';
  try {
    await api(`/api/v1/tokens/${tokenToRevoke.value.id}`, {
      method: 'DELETE',
    });
    tokens.value = tokens.value.filter(
      (token) => token.id !== tokenToRevoke.value?.id,
    );
    isRevokeModalOpen.value = false;
    tokenToRevoke.value = null;
  } catch {
    errorMessage.value = 'Unable to revoke this token. Please try again.';
  } finally {
    isRevoking.value = false;
  }
}

function formatDate(value: string | null) {
  return value ? new Date(value).toLocaleString() : '—';
}

onMounted(loadTokens);
</script>

<template>
  <div class="space-y-6">
    <div
      class="flex flex-col gap-4 sm:flex-row sm:items-start sm:justify-between"
    >
      <div>
        <h2 class="text-2xl font-bold tracking-tight text-highlighted">
          API tokens
        </h2>
        <p class="text-muted">
          Create scoped credentials for publishing packages from automation.
        </p>
      </div>
      <UButton
        label="Create token"
        icon="i-lucide-key-round"
        @click="openCreateModal"
      />
    </div>

    <UAlert
      v-if="errorMessage"
      color="error"
      variant="subtle"
      :description="errorMessage"
      icon="i-lucide-circle-alert"
    />

    <UCard>
      <UTable
        :data="tokens"
        :columns="columns"
        :loading="isLoading"
        class="w-full"
      >
        <template #name-cell="{ row }">
          <span class="font-medium text-highlighted">{{
            row.original.name
          }}</span>
        </template>
        <template #tokenPrefix-cell="{ row }">
          <code class="text-sm">{{ row.original.tokenPrefix }}…</code>
        </template>
        <template #scopes-cell="{ row }">
          <div class="flex flex-wrap gap-1">
            <UBadge
              v-for="scope in row.original.scopes"
              :key="scope"
              color="neutral"
              variant="subtle"
            >
              {{ scope }}
            </UBadge>
          </div>
        </template>
        <template #lastUsedAt-cell="{ row }">
          <span class="text-muted">{{
            formatDate(row.original.lastUsedAt)
          }}</span>
        </template>
        <template #expiresAt-cell="{ row }">
          <span class="text-muted">{{
            formatDate(row.original.expiresAt)
          }}</span>
        </template>
        <template #actions-cell="{ row }">
          <div class="flex justify-end">
            <UButton
              color="error"
              variant="ghost"
              icon="i-lucide-trash-2"
              aria-label="Revoke token"
              @click="openRevokeModal(row.original)"
            />
          </div>
        </template>
        <template #empty>
          <div class="py-10 text-center">
            <UIcon
              name="i-lucide-key-round"
              class="mx-auto size-8 text-dimmed"
            />
            <p class="mt-2 font-medium text-highlighted">No API tokens</p>
            <p class="text-sm text-muted">
              Create a token for a publishing workflow.
            </p>
          </div>
        </template>
      </UTable>
    </UCard>

    <UModal v-model:open="isCreateModalOpen">
      <template #content>
        <UCard>
          <template #header>
            <div>
              <h3 class="font-semibold text-highlighted">Create API token</h3>
              <p class="text-sm text-muted">
                Use a distinct token for each automation workflow.
              </p>
            </div>
          </template>
          <UForm :state="form" class="space-y-4" @submit="createToken">
            <UFormField label="Name" required>
              <UInput
                v-model="form.name"
                class="w-full"
                placeholder="GitHub Actions"
                maxlength="100"
              />
            </UFormField>
            <UFormField label="Expiration">
              <USelect
                v-model="form.expiresInDays"
                :items="expirationItems"
                value-key="value"
                class="w-full"
              />
            </UFormField>
            <fieldset class="space-y-2">
              <legend class="text-sm font-medium">Permissions</legend>
              <UCheckbox v-model="form.read" label="Read packages" />
              <UCheckbox v-model="form.publish" label="Publish packages" />
            </fieldset>
            <UFormField
              label="Allowed packages"
              hint="Optional"
              help="Leave empty for any package."
            >
              <USelectMenu
                v-model="form.allowedPackages"
                :items="packageItems"
                :loading="isLoadingPackages"
                :search-input="{ placeholder: 'Search packages' }"
                multiple
                class="w-full"
                placeholder="Select packages"
              />
              <p
                v-if="
                  packageError ||
                  (packageData && !Array.isArray(packageData.projects))
                "
                class="mt-1 text-sm text-error"
              >
                Unable to load packages. Reload the page to try again.
              </p>
            </UFormField>
            <div class="flex justify-end gap-3 pt-2">
              <UButton
                label="Cancel"
                color="neutral"
                variant="ghost"
                type="button"
                @click="isCreateModalOpen = false"
              />
              <UButton label="Create token" type="submit" :loading="isSaving" />
            </div>
          </UForm>
        </UCard>
      </template>
    </UModal>

    <UModal v-model:open="isRevealModalOpen">
      <template #content>
        <UCard>
          <template #header>
            <h3 class="font-semibold text-highlighted">Your token</h3>
          </template>
          <div class="space-y-4">
            <UAlert
              color="warning"
              variant="subtle"
              title="Copy this token now"
              description="This token will not be shown again. Store it in your CI provider's secret manager."
              icon="i-lucide-triangle-alert"
            />
            <div class="flex gap-2">
              <UInput
                :model-value="createdToken"
                readonly
                class="min-w-0 flex-1"
              />
              <UButton
                icon="i-lucide-copy"
                aria-label="Copy token"
                @click="copyToken"
              />
            </div>
            <div class="space-y-2 rounded-md bg-elevated p-3 text-sm">
              <p class="font-medium">uv</p>
              <code class="break-all"
                >uv publish --token {{ createdToken }}</code
              >
              <p class="font-medium">Twine</p>
              <code class="break-all"
                >TWINE_USERNAME=__token__ TWINE_PASSWORD={{
                  createdToken
                }}</code
              >
            </div>
            <div class="flex justify-end">
              <UButton label="Done" @click="isRevealModalOpen = false" />
            </div>
          </div>
        </UCard>
      </template>
    </UModal>

    <UModal v-model:open="isRevokeModalOpen">
      <template #content>
        <UCard>
          <template #header>
            <h3 class="font-semibold text-highlighted">Revoke token?</h3>
          </template>
          <p class="text-sm text-muted">
            <strong class="text-highlighted">{{ tokenToRevoke?.name }}</strong>
            will stop working immediately.
          </p>
          <div class="mt-6 flex justify-end gap-3">
            <UButton
              label="Cancel"
              color="neutral"
              variant="ghost"
              @click="isRevokeModalOpen = false"
            />
            <UButton
              label="Revoke token"
              color="error"
              icon="i-lucide-trash-2"
              :loading="isRevoking"
              @click="revokeToken"
            />
          </div>
        </UCard>
      </template>
    </UModal>
  </div>
</template>
