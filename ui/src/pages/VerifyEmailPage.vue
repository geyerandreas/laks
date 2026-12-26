<script setup lang="ts">
import { ref } from 'vue';
import { useRoute } from 'vue-router';
import { api } from '@/api';

const route = useRoute();
const status = ref<'ready' | 'pending' | 'success' | 'error'>('ready');
const errorMessage = ref('');

async function verifyEmail() {
  const token = route.query.token;
  if (typeof token !== 'string' || !/^[0-9a-f]{64}$/.test(token)) {
    errorMessage.value = 'This verification link is invalid or has expired.';
    status.value = 'error';
    return;
  }

  status.value = 'pending';
  try {
    await api('/api/v1/identity/verify-email', {
      method: 'POST',
      body: { token },
    });
    status.value = 'success';
  } catch (error: unknown) {
    const statusCode =
      typeof error === 'object' && error !== null && 'response' in error
        ? (error as { response?: { status?: number } }).response?.status
        : undefined;
    errorMessage.value =
      statusCode === 400
        ? 'This verification link is invalid or has expired.'
        : 'We could not verify your email right now. Please try again later.';
    status.value = 'error';
  }
}
</script>

<template>
  <main class="mx-auto flex min-h-screen max-w-lg items-center px-6">
    <UPageCard class="w-full text-center">
      <h1 class="text-xl font-semibold">Email verification</h1>
      <p v-if="status === 'ready'" class="mt-4">
        Confirm that you want to verify your email address.
      </p>
      <p v-else-if="status === 'pending'" class="mt-4" role="status">
        Verifying your email address...
      </p>
      <p v-else-if="status === 'success'" class="mt-4" role="status">
        Your email address has been successfully verified.
      </p>
      <p v-else class="mt-4 text-error" role="alert">{{ errorMessage }}</p>
      <UButton
        v-if="status === 'ready' || status === 'pending'"
        label="Verify email"
        class="mt-4"
        :loading="status === 'pending'"
        :disabled="status === 'pending'"
        @click="verifyEmail"
      />
      <ULink
        v-if="status === 'success'"
        to="/settings/general"
        class="mt-4 inline-block font-medium text-primary"
      >
        Continue to settings
      </ULink>
      <ULink
        v-if="status === 'error'"
        to="/settings/general"
        class="mt-4 inline-block font-medium text-primary"
      >
        Request another verification email in settings
      </ULink>
    </UPageCard>
  </main>
</template>
