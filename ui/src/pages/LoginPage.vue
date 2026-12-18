<script setup lang="ts">
import * as z from 'zod';
import type { FormSubmitEvent, AuthFormField } from '@nuxt/ui';
import { onMounted, ref } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { api, apiBase } from '@/api';

const router = useRouter();
const route = useRoute();
const isSubmitting = ref(false);
const errorMessage = ref('');
const githubEnabled = ref(false);
const providerLoadFailed = ref(false);

onMounted(async () => {
  try {
    const providers = await api<{ github: boolean }>(
      '/api/v1/identity/providers',
    );
    githubEnabled.value = providers.github;
  } catch {
    providerLoadFailed.value = true;
  }
});

const fields: AuthFormField[] = [
  {
    name: 'email',
    type: 'email',
    label: 'Email',
    placeholder: 'Enter your email',
    required: true,
  },
  {
    name: 'password',
    label: 'Password',
    type: 'password',
    placeholder: 'Enter your password',
    required: true,
  },
  {
    name: 'remember',
    label: 'Remember me',
    type: 'checkbox',
  },
];

const schema = z.object({
  email: z.email('Invalid email'),
  password: z.string('Password is required'),
});

type Schema = z.output<typeof schema>;

async function onSubmit(payload: FormSubmitEvent<Schema>) {
  errorMessage.value = '';
  isSubmitting.value = true;

  try {
    await api('/api/v1/identity/login', {
      method: 'POST',
      credentials: 'include',
      body: payload.data,
    });

    await router.push('/');
  } catch (error: unknown) {
    const status =
      typeof error === 'object' && error !== null && 'response' in error
        ? (error as { response?: { status?: number } }).response?.status
        : undefined;

    errorMessage.value =
      status === 401
        ? 'The email or password is incorrect.'
        : 'Unable to sign in right now. Please try again.';
  } finally {
    isSubmitting.value = false;
  }
}
</script>

<template>
  <div class="min-h-screen bg-elevated/20">
    <main
      class="mx-auto flex min-h-[calc(100vh-4rem)] w-full max-w-6xl items-center justify-center px-4 py-12 sm:px-6 lg:px-8"
    >
      <UPageCard class="w-full max-w-md shadow-xl shadow-primary/5">
        <UAuthForm
          :schema="schema"
          title="Welcome back"
          description="Sign in to manage your private Python packages."
          icon="i-lucide-lock"
          :fields="fields"
          :loading="isSubmitting"
          :submit="{ label: 'Sign in', block: true }"
          @submit="onSubmit"
        >
          <template #validation>
            <UAlert
              v-if="errorMessage"
              color="error"
              variant="subtle"
              :description="errorMessage"
              icon="i-lucide-circle-alert"
            />
            <UAlert
              v-else-if="route.query.oauth_error === 'email_in_use'"
              color="error"
              variant="subtle"
              description="That GitHub email already belongs to a Laks account. Please sign in with that account instead."
              icon="i-lucide-circle-alert"
            />
            <UAlert
              v-else-if="route.query.oauth_error === 'github'"
              color="error"
              variant="subtle"
              description="GitHub sign-in was cancelled or failed. Please try again."
              icon="i-lucide-circle-alert"
            />
            <UAlert
              v-else-if="providerLoadFailed"
              color="warning"
              variant="subtle"
              description="Could not load sign-in provider settings. Password sign-in is still available."
              icon="i-lucide-circle-alert"
            />
          </template>
          <template #footer>
            <p class="text-center text-sm text-muted">
              Don't have an account?
              <ULink
                to="/register"
                class="font-medium text-primary hover:underline"
              >
                Create one
              </ULink>
            </p>
          </template>
        </UAuthForm>
        <template v-if="githubEnabled">
          <USeparator label="or" class="my-4" />
          <a
            :href="`${apiBase}/api/v1/identity/github`"
            class="flex w-full items-center justify-center gap-2 rounded-md border border-default px-4 py-2 text-sm font-medium hover:bg-elevated"
          >
            <UIcon name="i-lucide-github" />
            Continue with GitHub
          </a>
        </template>
      </UPageCard>
    </main>
  </div>
</template>
