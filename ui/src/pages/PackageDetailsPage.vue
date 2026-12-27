<script setup lang="ts">
import { rcompare, valid } from '@renovatebot/pep440';
import { computed, ref, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { z } from 'zod';
import { api, apiBase } from '@/api';
import { packageDetails } from '@/composables/usePackages';
import type { ProjectDetailsJson, ProjectDetailsLaksJson } from '@/types/api';
import { renderPackageDescription } from '@/utils/packageDescription';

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
  provides_extras: z.array(z.string()).nullish(),
  requires_external: z.array(z.string()).nullish(),
  keywords: z.string().nullish(),
  classifiers: z.array(z.string()).nullish(),
  project_urls: z.array(z.string()).nullish(),
});

const warehouseSchema = z.object({
  releases: z.record(
    z.string(),
    z.array(
      z.object({
        filename: z.string(),
        packagetype: z.string(),
        size: z.number().nonnegative(),
        upload_time_iso_8601: z.string().nullish(),
      }),
    ),
  ),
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
const router = useRouter();
const details = ref<ReturnType<typeof parseDetails> | null>(null);
const simple = ref<ProjectDetailsJson | null>(null);
const warehouse = ref<z.infer<typeof warehouseSchema> | null>(null);
const warehouseError = ref(false);
const localPackages = ref<Set<string> | null>(null);
const localPackagesError = ref(false);
const selectedVersion = ref('');
const copiedHash = ref<string | null>(null);
const clipboardError = ref(false);
const copiedCommand = ref('');
const commandError = ref(false);
const showDescriptionSource = ref(false);
const loading = ref(true);
const error = ref(false);
const tabs = [
  { label: 'Overview', value: 'overview', slot: 'overview' },
  { label: 'Distribution files', value: 'files', slot: 'files' },
];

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
    warehouse.value = null;
    warehouseError.value = false;
    localPackages.value = null;
    localPackagesError.value = false;
    showDescriptionSource.value = false;
    const url = `/api/v1/registry/${encodeURIComponent(name)}/`;
    void api<unknown>('/api/v1/registry/', {
      headers: { accept: 'application/vnd.laks.v1+json' },
    })
      .then((response) => {
        const projects = z
          .object({ projects: z.array(z.object({ name: z.string() })) })
          .parse(response).projects;
        if (active) {
          localPackages.value = new Set(
            projects.map((project) => normalizeName(project.name)),
          );
        }
      })
      .catch(() => {
        if (active) localPackagesError.value = true;
      });
    void api<unknown>(`/api/v1/registry/${encodeURIComponent(name)}/json`)
      .then((response) => {
        if (active) warehouse.value = warehouseSchema.parse(response);
      })
      .catch(() => {
        if (active) warehouseError.value = true;
      });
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
      selectRequestedVersion();
    } catch {
      if (active) error.value = true;
    } finally {
      if (active) loading.value = false;
    }
  },
  { immediate: true },
);

const versions = computed(() =>
  [...new Set(details.value?.files.map((file) => file.metadata.version))].sort(
    (a, b) => {
      if (valid(a) && valid(b)) return rcompare(a, b);
      if (valid(a)) return -1;
      if (valid(b)) return 1;
      return b.localeCompare(a);
    },
  ),
);
function selectRequestedVersion() {
  const requested = route.query.version;
  selectedVersion.value =
    typeof requested === 'string' && versions.value.includes(requested)
      ? requested
      : (versions.value[0] ?? '');
}

watch(() => route.query.version, selectRequestedVersion);
watch(selectedVersion, () => {
  showDescriptionSource.value = false;
});

function selectVersion(version: string) {
  selectedVersion.value = version;
  void router.replace({ query: { ...route.query, version } });
}

const releaseFiles = computed(
  () =>
    details.value?.files.filter(
      (file) => file.metadata.version === selectedVersion.value,
    ) ?? [],
);
const metadata = computed(() => releaseFiles.value[0]?.metadata);
const fileDetails = computed(
  () => new Map(simple.value?.files.map((file) => [file.filename, file])),
);
const warehouseFiles = computed(
  () =>
    new Map(
      (warehouse.value?.releases[selectedVersion.value] ?? []).map((file) => [
        file.filename,
        file,
      ]),
    ),
);
const descriptionHtml = computed(() =>
  metadata.value?.description
    ? renderPackageDescription(
        metadata.value.description,
        metadata.value.description_content_type,
      )
    : null,
);
const indexUrl = computed(
  () => new URL('/api/v1/registry/', apiBase || window.location.origin).href,
);
function shellQuote(value: string) {
  return `'${value.replace(/'/g, "'\\''")}'`;
}
const installCommands = computed(() => {
  const requirement = `${details.value?.project_name ?? ''}==${selectedVersion.value}`;
  return [
    {
      name: 'pip',
      command: `python -m pip install --index-url ${shellQuote(indexUrl.value)} ${shellQuote(requirement)}`,
    },
    {
      name: 'uv',
      command: `uv pip install --index-url ${shellQuote(indexUrl.value)} ${shellQuote(requirement)}`,
    },
  ];
});
const dateFormat = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium' });
function formatDate(value: string | null | undefined) {
  if (!value) return null;
  const date = new Date(value);
  return Number.isNaN(date.getTime()) ? null : dateFormat.format(date);
}

function isYanked(filename: string) {
  const yanked = fileDetails.value.get(filename)?.yanked;
  return yanked === true || typeof yanked === 'string';
}

function normalizeName(name: string) {
  return name.toLowerCase().replace(/[-_.]+/g, '-');
}

function localDependency(requirement: string) {
  const name = requirement.match(/^\s*([a-zA-Z0-9][a-zA-Z0-9._-]*)/)?.[1];
  return name && localPackages.value?.has(normalizeName(name)) ? name : null;
}

function formatBytes(bytes: number) {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 ** 2) return `${(bytes / 1024).toFixed(1)} KiB`;
  if (bytes < 1024 ** 3) return `${(bytes / 1024 ** 2).toFixed(1)} MiB`;
  return `${(bytes / 1024 ** 3).toFixed(1)} GiB`;
}

async function copyCommand(command: string) {
  try {
    await navigator.clipboard.writeText(command);
    copiedCommand.value = command;
    commandError.value = false;
  } catch {
    copiedCommand.value = '';
    commandError.value = true;
  }
}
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
        <div class="grid gap-6 lg:grid-cols-[minmax(0,1fr)_18rem]">
          <UTabs :items="tabs" default-value="overview" class="min-w-0">
            <template #overview>
              <div class="space-y-6">
                <section aria-labelledby="install-heading">
                  <h2
                    id="install-heading"
                    class="mb-3 text-lg font-semibold text-highlighted"
                  >
                    Install
                  </h2>
                  <UAlert
                    v-if="commandError"
                    color="error"
                    variant="soft"
                    title="Unable to copy command"
                    description="Select and copy the command manually."
                    class="mb-3"
                  />
                  <div class="space-y-2">
                    <div
                      v-for="item in installCommands"
                      :key="item.name"
                      class="flex items-start gap-2 rounded border border-default p-3"
                    >
                      <div class="min-w-0 flex-1">
                        <span class="text-xs font-medium text-muted">{{
                          item.name
                        }}</span>
                        <code
                          class="mt-1 block break-all text-sm text-highlighted"
                          >{{ item.command }}</code
                        >
                      </div>
                      <UButton
                        color="neutral"
                        variant="outline"
                        size="xs"
                        icon="i-lucide-copy"
                        :aria-label="`Copy ${item.name} install command`"
                        @click="copyCommand(item.command)"
                      >
                        {{ copiedCommand === item.command ? 'Copied' : 'Copy' }}
                      </UButton>
                    </div>
                  </div>
                </section>
                <section
                  v-if="metadata?.description"
                  aria-labelledby="description-heading"
                >
                  <div class="mb-3 flex items-center justify-between gap-3">
                    <h2
                      id="description-heading"
                      class="text-lg font-semibold text-highlighted"
                    >
                      Description
                    </h2>
                    <UButton
                      v-if="descriptionHtml"
                      color="neutral"
                      variant="ghost"
                      size="xs"
                      @click="showDescriptionSource = !showDescriptionSource"
                    >
                      {{
                        showDescriptionSource ? 'Show rendered' : 'Show source'
                      }}
                    </UButton>
                  </div>
                  <div
                    v-if="descriptionHtml && !showDescriptionSource"
                    class="package-description text-sm text-toned"
                    v-html="descriptionHtml"
                  />
                  <p
                    v-else
                    class="whitespace-pre-wrap wrap-break-word text-sm text-toned"
                  >
                    {{ metadata.description }}
                  </p>
                </section>
              </div>
            </template>
            <template #files>
              <section aria-labelledby="files-heading">
                <h2
                  id="files-heading"
                  class="mb-3 text-lg font-semibold text-highlighted"
                >
                  Distribution files
                </h2>
                <p v-if="warehouseError" class="mb-3 text-sm text-muted">
                  Upload dates and file details are unavailable.
                </p>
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
                        v-if="isYanked(file.filename)"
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
                      <p
                        v-if="warehouseFiles.get(file.filename)"
                        class="text-xs text-muted"
                      >
                        {{
                          warehouseFiles.get(file.filename)?.packagetype ===
                          'bdist_wheel'
                            ? 'Wheel'
                            : warehouseFiles.get(file.filename)?.packagetype ===
                                'sdist'
                              ? 'Source distribution'
                              : warehouseFiles.get(file.filename)?.packagetype
                        }}
                        · Archive size:
                        {{
                          formatBytes(
                            warehouseFiles.get(file.filename)?.size ?? 0,
                          )
                        }}
                        <span
                          v-if="
                            formatDate(
                              warehouseFiles.get(file.filename)
                                ?.upload_time_iso_8601,
                            )
                          "
                        >
                          · Uploaded
                          {{
                            formatDate(
                              warehouseFiles.get(file.filename)
                                ?.upload_time_iso_8601,
                            )
                          }}
                        </span>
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
                              fileDetails.get(file.filename)?.hashes.sha256 ??
                                '',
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
                        v-if="
                          fileDetails.get(file.filename)?.['requires-python']
                        "
                        class="text-xs text-muted"
                      >
                        Python:
                        {{
                          fileDetails.get(file.filename)?.['requires-python']
                        }}
                      </p>
                    </li>
                  </ul>
                </UCard>
              </section>
            </template>
          </UTabs>

          <section aria-labelledby="metadata-heading">
            <div class="mb-6 space-y-2">
              <label
                for="package-version"
                class="block mb-3 text-lg font-semibold text-highlighted"
              >
                Release
              </label>
              <USelectMenu
                id="package-version"
                :model-value="selectedVersion"
                :items="versions"
                class="w-full"
                @update:model-value="selectVersion"
              />
            </div>
            <h2
              id="metadata-heading"
              class="mb-3 text-lg font-semibold text-highlighted"
            >
              Details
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
                  <dt class="text-muted">Direct dependency requirements</dt>
                  <dd class="mt-1">
                    <p class="mb-2 text-xs text-muted">
                      Markers and extras determine when a requirement applies.
                    </p>
                    <p
                      v-if="localPackagesError"
                      class="mb-2 text-xs text-muted"
                    >
                      Local package links are unavailable.
                    </p>
                    <ul class="space-y-1">
                      <li
                        v-for="dependency in metadata.requires_dist"
                        :key="dependency"
                        class="wrap-break-word text-highlighted"
                      >
                        <template v-if="localDependency(dependency)">
                          <RouterLink
                            :to="`/package/${encodeURIComponent(localDependency(dependency) ?? '')}/details`"
                            class="text-primary hover:underline"
                            >{{ localDependency(dependency) }}</RouterLink
                          >{{
                            dependency
                              .trimStart()
                              .slice(localDependency(dependency)?.length)
                          }}
                        </template>
                        <template v-else>{{ dependency }}</template>
                      </li>
                    </ul>
                  </dd>
                </div>
                <div v-if="metadata?.provides_extras?.length">
                  <dt class="text-muted">Optional extras</dt>
                  <dd class="mt-1 flex flex-wrap gap-1">
                    <UBadge
                      v-for="extra in metadata.provides_extras"
                      :key="extra"
                      color="neutral"
                      variant="subtle"
                      >{{ extra }}</UBadge
                    >
                  </dd>
                </div>
                <div v-if="metadata?.requires_external?.length">
                  <dt class="text-muted">External requirements</dt>
                  <dd class="mt-1">
                    <ul class="space-y-1">
                      <li
                        v-for="requirement in metadata.requires_external"
                        :key="requirement"
                        class="wrap-break-word text-highlighted"
                      >
                        {{ requirement }}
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
                    !metadata?.provides_extras?.length &&
                    !metadata?.requires_external?.length &&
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

<style scoped>
.package-description {
  overflow-wrap: anywhere;
  line-height: 1.65;
}
.package-description :deep(h1),
.package-description :deep(h2),
.package-description :deep(h3) {
  margin: 1.25em 0 0.5em;
  font-weight: 600;
  color: var(--ui-text-highlighted);
}
.package-description :deep(h1) {
  font-size: 1.25rem;
}
.package-description :deep(h2) {
  font-size: 1.125rem;
}
.package-description :deep(p),
.package-description :deep(pre),
.package-description :deep(ul),
.package-description :deep(ol),
.package-description :deep(blockquote) {
  margin: 0.75em 0;
}
.package-description :deep(ul) {
  list-style: disc;
  padding-inline-start: 1.5rem;
}
.package-description :deep(ol) {
  list-style: decimal;
  padding-inline-start: 1.5rem;
}
.package-description :deep(a) {
  color: var(--ui-primary);
  text-decoration: underline;
}
.package-description :deep(pre) {
  overflow-x: auto;
  padding: 0.75rem;
  background: var(--ui-bg-elevated);
}
.package-description :deep(blockquote) {
  border-inline-start: 2px solid var(--ui-border);
  padding-inline-start: 1rem;
}
</style>
