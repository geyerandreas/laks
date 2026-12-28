<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { useRoute } from 'vue-router';
import { z } from 'zod';
import { api, apiBase } from '@/api';
import CodeGroup from '@/components/CodeGroup.vue';
import { packageDetails } from '@/composables/usePackages';
import type { ProjectDetailsJson, ProjectDetailsLaksJson } from '@/types/api';

const metadataSchema = z.object({
  version: z.string(),
  summary: z.string().nullish(),
  description: z.string().nullish(),
  description_content_type: z.string().nullish(),
  author: z.string().nullish(),
  author_email: z.string().nullish(),
  maintainer: z.string().nullish(),
  maintainer_email: z.string().nullish(),
  license: z.string().nullish(),
  license_expression: z.string().nullish(),
  home_page: z.string().nullish(),
  requires_python: z.string().nullish(),
  requires_dist: z.array(z.string()).nullish(),
  keywords: z.string().nullish(),
  classifiers: z.array(z.string()).nullish(),
  project_urls: z.array(z.string()).nullish(),
});

function parseDetails(details: ProjectDetailsLaksJson) {
  return {
    ...details,
    files: details.files.map((file) => ({
      ...file,
      metadata: metadataSchema.parse(file.metadata),
    })),
  };
}

const route = useRoute();
const details = ref<ReturnType<typeof parseDetails> | null>(null);
const simple = ref<ProjectDetailsJson | null>(null);
const selectedVersion = ref('');
const copiedHash = ref<string | null>(null);
const clipboardError = ref(false);
const loading = ref(true);
const error = ref(false);

watch(
  () => String(route.params.name),
  async (name, _previous, onCleanup) => {
    let active = true;
    onCleanup(() => {
      active = false;
    });
    loading.value = true;
    error.value = false;
    details.value = null;
    simple.value = null;
    const url = `/api/v1/registry/${encodeURIComponent(name)}/`;
    try {
      const [metadata, files] = await Promise.all([
        packageDetails(name),
        api<ProjectDetailsJson>(url, {
          headers: { accept: 'application/vnd.pypi.simple.v1+json' },
        }),
      ]);
      if (!active) return;
      details.value = parseDetails(metadata);
      simple.value = files;
      selectedVersion.value =
        details.value.files[details.value.files.length - 1]?.metadata.version ??
        '';
    } catch {
      if (active) error.value = true;
    } finally {
      if (active) loading.value = false;
    }
  },
  { immediate: true },
);

const versions = computed(() =>
  [
    ...new Set(details.value?.files.map((file) => file.metadata.version)),
  ].reverse(),
);
const releaseFiles = computed(
  () =>
    details.value?.files.filter(
      (file) => file.metadata.version === selectedVersion.value,
    ) ?? [],
);
const metadata = computed(() => releaseFiles.value[0]?.metadata);
const installCommands = computed(() => {
  const packageName = details.value?.project_name;
  if (!packageName || !selectedVersion.value) return [];

  const packageVersion = `${packageName}==${selectedVersion.value}`;
  return [
    { label: 'pip', command: `pip install ${packageVersion}` },
    { label: 'uv', command: `uv add ${packageVersion}` },
  ];
});
const fileDetails = computed(
  () => new Map(simple.value?.files.map((file) => [file.filename, file])),
);
const projectLinks = computed(() =>
  [
    ...(metadata.value?.project_urls ?? []).flatMap((projectUrl) => {
      const separator = projectUrl.indexOf(', ');
      if (separator <= 0) return [];
      return [
        {
          label: projectUrl.slice(0, separator),
          rawUrl: projectUrl.slice(separator + 2),
        },
      ];
    }),
    ...(metadata.value?.home_page
      ? [{ label: 'Homepage', rawUrl: metadata.value.home_page }]
      : []),
  ].flatMap(({ label, rawUrl }) => {
    try {
      const url = new URL(rawUrl);
      return ['http:', 'https:'].includes(url.protocol)
        ? [{ label, url: url.href }]
        : [];
    } catch {
      return [];
    }
  }),
);
const keywords = computed(() => {
  const value = metadata.value?.keywords;
  return value
    ? value
        .split(',')
        .map((keyword) => keyword.trim())
        .filter(Boolean)
    : [];
});

function downloadUrl(filename: string) {
  const url = fileDetails.value.get(filename)?.url;
  if (!url) return null;

  try {
    const base = apiBase || window.location.origin;
    const projectUrl = new URL(
      `/api/v1/registry/simple/${encodeURIComponent(details.value?.project_name ?? '')}/`,
      `${base}/`,
    );
    const resolved = new URL(url, projectUrl);
    return ['http:', 'https:'].includes(resolved.protocol)
      ? resolved.href
      : null;
  } catch {
    return null;
  }
}

async function copySha256(hash: string) {
  try {
    await navigator.clipboard.writeText(hash);
    copiedHash.value = hash;
    clipboardError.value = false;
  } catch {
    copiedHash.value = null;
    clipboardError.value = true;
  }
}
</script>

<template>
  <div class="space-y-6">
    <RouterLink
      to="/packages"
      class="inline-flex items-center gap-2 text-sm text-muted hover:text-primary focus-visible:outline-2 focus-visible:outline-primary"
    >
      <UIcon name="i-lucide-arrow-left" aria-hidden="true" />
      All packages
    </RouterLink>

    <UEmpty v-if="loading" variant="naked" loading title="Loading package..." />
    <UAlert
      v-else-if="error"
      color="error"
      variant="soft"
      icon="i-lucide-alert-circle"
      title="Unable to load package"
      description="Check the package name and try again."
    />
    <template v-else-if="details">
      <header class="space-y-2">
        <h1
          class="text-2xl font-bold tracking-tight text-highlighted break-all"
        >
          {{ details.project_name }}
        </h1>
        <p v-if="metadata?.summary" class="max-w-3xl text-muted">
          {{ metadata.summary }}
        </p>
      </header>

      <UAlert
        v-if="!versions.length"
        color="neutral"
        variant="soft"
        icon="i-lucide-package"
        title="No files available"
        description="This package has no distributions to display."
      />
      <template v-else>
        <div class="flex flex-wrap items-center gap-3">
          <label
            for="package-version"
            class="text-sm font-medium text-highlighted"
          >
            Release
          </label>
          <USelectMenu
            v-model="selectedVersion"
            id="package-version"
            :items="versions"
            class="w-48"
          />
        </div>

        <section aria-labelledby="install-heading">
          <h2
            id="install-heading"
            class="mb-3 text-lg font-semibold text-highlighted"
          >
            Install
          </h2>
          <CodeGroup :items="installCommands" label="Install with" />
        </section>

        <div class="grid gap-6 lg:grid-cols-[minmax(0,1fr)_18rem]">
          <div class="min-w-0 space-y-6">
            <section
              v-if="metadata?.description"
              aria-labelledby="description-heading"
            >
              <h2
                id="description-heading"
                class="mb-3 text-lg font-semibold text-highlighted"
              >
                Description
              </h2>
              <p class="whitespace-pre-wrap wrap-break-word text-sm text-toned">
                {{ metadata.description }}
              </p>
            </section>

            <section aria-labelledby="files-heading">
              <h2
                id="files-heading"
                class="mb-3 text-lg font-semibold text-highlighted"
              >
                Distribution files
              </h2>
              <UAlert
                v-if="clipboardError"
                color="error"
                variant="soft"
                title="Unable to copy SHA256"
                description="Select and copy the hash manually."
                class="mb-3"
              />
              <UCard :ui="{ body: 'p-0 sm:p-0' }">
                <ul class="divide-y divide-default">
                  <li
                    v-for="file in releaseFiles"
                    :key="file.filename"
                    class="space-y-2 p-4"
                  >
                    <UBadge
                      v-if="fileDetails.get(file.filename)?.yanked"
                      color="error"
                      variant="subtle"
                      :aria-label="
                        typeof fileDetails.get(file.filename)?.yanked ===
                        'string'
                          ? `Yanked release: ${fileDetails.get(file.filename)?.yanked}`
                          : 'Yanked release'
                      "
                    >
                      {{
                        typeof fileDetails.get(file.filename)?.yanked ===
                        'string'
                          ? `Yanked: ${fileDetails.get(file.filename)?.yanked}`
                          : 'Yanked'
                      }}
                    </UBadge>
                    <a
                      v-if="downloadUrl(file.filename)"
                      :href="downloadUrl(file.filename) ?? undefined"
                      class="inline-flex max-w-full items-start gap-2 text-sm font-medium text-primary hover:underline focus-visible:outline-2 focus-visible:outline-primary"
                    >
                      <UIcon
                        name="i-lucide-download"
                        class="mt-0.5 shrink-0"
                        aria-hidden="true"
                      />
                      <span class="break-all">{{ file.filename }}</span>
                    </a>
                    <p
                      v-else
                      class="break-all text-sm font-medium text-highlighted"
                    >
                      {{ file.filename }}
                    </p>
                    <div
                      v-if="fileDetails.get(file.filename)?.hashes.sha256"
                      class="flex flex-wrap items-center gap-2 break-all text-xs text-muted"
                    >
                      <span>
                        SHA256:
                        {{ fileDetails.get(file.filename)?.hashes.sha256 }}
                      </span>
                      <UButton
                        size="xs"
                        color="neutral"
                        variant="outline"
                        icon="i-lucide-copy"
                        :aria-label="`Copy SHA256 for ${file.filename}`"
                        @click="
                          copySha256(
                            fileDetails.get(file.filename)?.hashes.sha256 ?? '',
                          )
                        "
                      >
                        {{
                          copiedHash ===
                          fileDetails.get(file.filename)?.hashes.sha256
                            ? 'Copied'
                            : 'Copy SHA256'
                        }}
                      </UButton>
                    </div>
                    <p
                      v-if="fileDetails.get(file.filename)?.['requires-python']"
                      class="text-xs text-muted"
                    >
                      Python:
                      {{ fileDetails.get(file.filename)?.['requires-python'] }}
                    </p>
                  </li>
                </ul>
              </UCard>
            </section>
          </div>

          <section aria-labelledby="metadata-heading">
            <h2
              id="metadata-heading"
              class="mb-3 text-lg font-semibold text-highlighted"
            >
              Release details
            </h2>
            <UCard>
              <dl class="space-y-4 text-sm">
                <div v-if="metadata?.requires_python">
                  <dt class="text-muted">Requires Python</dt>
                  <dd class="mt-1 wrap-break-word text-highlighted">
                    {{ metadata.requires_python }}
                  </dd>
                </div>
                <div v-if="metadata?.author">
                  <dt class="text-muted">Author</dt>
                  <dd class="mt-1 wrap-break-word text-highlighted">
                    {{ metadata.author
                    }}<span v-if="metadata.author_email">
                      ({{ metadata.author_email }})</span
                    >
                  </dd>
                </div>
                <div v-if="metadata?.maintainer || metadata?.maintainer_email">
                  <dt class="text-muted">Maintainer</dt>
                  <dd class="mt-1 wrap-break-word text-highlighted">
                    {{ metadata.maintainer || metadata.maintainer_email }}
                  </dd>
                </div>
                <div v-if="metadata?.license_expression || metadata?.license">
                  <dt class="text-muted">License</dt>
                  <dd class="mt-1 wrap-break-word text-highlighted">
                    {{ metadata.license_expression || metadata.license }}
                  </dd>
                </div>
                <div v-if="metadata?.requires_dist?.length">
                  <dt class="text-muted">Dependencies</dt>
                  <dd class="mt-1">
                    <ul class="space-y-1">
                      <li
                        v-for="dependency in metadata.requires_dist"
                        :key="dependency"
                        class="wrap-break-word text-highlighted"
                      >
                        {{ dependency }}
                      </li>
                    </ul>
                  </dd>
                </div>
                <div v-if="projectLinks.length">
                  <dt class="text-muted">Project links</dt>
                  <dd class="mt-1">
                    <ul class="space-y-1">
                      <li v-for="link in projectLinks" :key="link.label">
                        <a
                          :href="link.url"
                          target="_blank"
                          rel="noopener noreferrer"
                          class="text-primary hover:underline"
                        >
                          {{ link.label }}
                        </a>
                      </li>
                    </ul>
                  </dd>
                </div>
                <div v-if="keywords.length">
                  <dt class="text-muted">Keywords</dt>
                  <dd class="mt-1 flex flex-wrap gap-1">
                    <UBadge
                      v-for="keyword in keywords"
                      :key="keyword"
                      color="neutral"
                      variant="subtle"
                    >
                      {{ keyword }}
                    </UBadge>
                  </dd>
                </div>
                <div v-if="metadata?.classifiers?.length">
                  <dt class="text-muted">Classifiers</dt>
                  <dd class="mt-1">
                    <ul class="space-y-1">
                      <li
                        v-for="classifier in metadata.classifiers"
                        :key="classifier"
                        class="wrap-break-word text-highlighted"
                      >
                        {{ classifier }}
                      </li>
                    </ul>
                  </dd>
                </div>
                <div
                  v-if="
                    !metadata?.requires_python &&
                    !metadata?.author &&
                    !metadata?.maintainer &&
                    !metadata?.maintainer_email &&
                    !metadata?.license_expression &&
                    !metadata?.license &&
                    !metadata?.requires_dist?.length &&
                    !projectLinks.length &&
                    !keywords.length &&
                    !metadata?.classifiers?.length
                  "
                  class="text-muted"
                >
                  No additional metadata available.
                </div>
              </dl>
            </UCard>
          </section>
        </div>
      </template>
    </template>
  </div>
</template>
