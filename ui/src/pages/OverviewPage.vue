<script setup lang="ts">
import { computed } from 'vue';
import { usePackageList } from '@/composables/usePackages';

const { data, isFetching, error } = usePackageList();
const stats = computed(() => [
  {
    name: 'Python Packages',
    value: data.value?.projects.length ?? 0,
    icon: 'i-lucide-package',
  },
  {
    name: 'Total Downloads',
    value:
      data.value?.projects.reduce(
        (total, project) => total + project.total_downloads,
        0,
      ) ?? 0,
    icon: 'i-lucide-download',
  },
]);

const numberFormat = new Intl.NumberFormat();
</script>

<template>
  <div>
    <!-- Welcome Header -->
    <div>
      <h2
        class="text-2xl font-bold tracking-tight text-gray-900 dark:text-white"
      >
        Welcome back, developer!
      </h2>
      <p class="text-gray-500 dark:text-gray-400">
        Manage your private Python repository and deployments.
      </p>
    </div>

    <!-- Quick Metrics Grid -->
    <div class="my-4 grid grid-cols-1 gap-5 sm:grid-cols-2">
      <UCard v-for="stat in stats" :key="stat.name" class="overflow-hidden">
        <div class="flex items-center justify-between">
          <div>
            <p
              class="text-sm font-medium text-gray-500 truncate dark:text-gray-400"
            >
              {{ stat.name }}
            </p>
            <p
              class="mt-1 text-3xl font-semibold text-gray-900 dark:text-white"
            >
              {{
                isFetching
                  ? 'Loading...'
                  : error
                    ? 'Unavailable'
                    : numberFormat.format(stat.value)
              }}
            </p>
          </div>
          <div class="p-3 bg-primary-50 dark:bg-primary-950/50 rounded-lg">
            <UIcon :name="stat.icon" class="w-6 h-6 text-primary-500" />
          </div>
        </div>
      </UCard>
    </div>

    <!-- Quick Twine Instructions -->
    <UAlert
      icon="i-lucide-terminal"
      color="primary"
      variant="soft"
      title="Quick PIP Configuration"
      description="pip install --extra-index-url https://your-domain.local your-package"
      class="my-6"
    />
  </div>
</template>
