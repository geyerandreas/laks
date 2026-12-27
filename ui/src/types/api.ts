/* eslint-disable */
/* tslint:disable */
// @ts-nocheck
/*
 * ---------------------------------------------------------------
 * ## THIS FILE WAS GENERATED VIA SWAGGER-TYPESCRIPT-API        ##
 * ##                                                           ##
 * ## AUTHOR: acacode                                           ##
 * ## SOURCE: https://github.com/acacode/swagger-typescript-api ##
 * ---------------------------------------------------------------
 */

/**
 * API-facing mirror of [`laks_settings::database::PostgresSslMode`].
 *
 * `laks-settings` deliberately has no `utoipa` dependency, so the settings
 * routes keep their own request/response DTOs (mirroring the convention in
 * `routes/user.rs`, where `UserPublic` is distinct from `laks_db::users::User`).
 */
export enum DatabaseSslModeDto {
  Disable = 'disable',
  Allow = 'allow',
  Prefer = 'prefer',
  Require = 'require',
  VerifyCa = 'verify-ca',
  VerifyFull = 'verify-full',
}

export interface ChangePasswordRequest {
  currentPassword: string;
  newPassword: string;
}

export interface CreateTokenRequest {
  allowedPackages?: string[] | null;
  /** @format int64 */
  expiresInDays?: number | null;
  name: string;
  scopes: string[];
}

export type CreatedTokenResponse = TokenResponse & {
  token: string;
};

/**
 * A database configuration as returned to API clients. Never echoes a
 * configured postgres password back (`password_set` reports whether one is
 * stored, matching the `UserPublic`/`MailSettings` secret-masking convention).
 */
export type DatabaseConfigDto =
  | {
      path: string;
      type: 'sqlite';
    }
  | {
      database: string;
      host: string;
      password_set: boolean;
      /**
       * @format int32
       * @min 0
       */
      port: number;
      /**
       * API-facing mirror of [`laks_settings::database::PostgresSslMode`].
       *
       * `laks-settings` deliberately has no `utoipa` dependency, so the settings
       * routes keep their own request/response DTOs (mirroring the convention in
       * `routes/user.rs`, where `UserPublic` is distinct from `laks_db::users::User`).
       */
      sslmode: DatabaseSslModeDto;
      type: 'postgres';
      user: string;
    };

export interface DatabaseEnvOverridesDto {
  backend: boolean;
  database: boolean;
  host: boolean;
  password: boolean;
  path: boolean;
  port: boolean;
  sslmode: boolean;
  user: boolean;
}

/**
 * A requested database configuration change.
 *
 * For the postgres variant, `password` follows "keep unless provided"
 * semantics: omitted or `null` keeps whatever password is already stored,
 * an empty string explicitly clears it, and any other value replaces it.
 */
export type DatabaseSettingsRequest =
  | {
      path: string;
      type: 'sqlite';
    }
  | {
      database: string;
      host: string;
      password?: string | null;
      /**
       * @format int32
       * @min 0
       */
      port: number;
      /**
       * API-facing mirror of [`laks_settings::database::PostgresSslMode`].
       *
       * `laks-settings` deliberately has no `utoipa` dependency, so the settings
       * routes keep their own request/response DTOs (mirroring the convention in
       * `routes/user.rs`, where `UserPublic` is distinct from `laks_db::users::User`).
       */
      sslmode: DatabaseSslModeDto;
      type: 'postgres';
      user: string;
    };

export interface DatabaseSettingsResponse {
  /**
   * A database configuration as returned to API clients. Never echoes a
   * configured postgres password back (`password_set` reports whether one is
   * stored, matching the `UserPublic`/`MailSettings` secret-masking convention).
   */
  database: DatabaseConfigDto;
  /**
   * Which fields of `database` are pinned by a process environment
   * variable and therefore cannot be changed by this API alone.
   */
  env_overrides: DatabaseEnvOverridesDto;
  /**
   * Whether the persisted config has diverged from what the running
   * process actually connected with, i.e. a restart is required for a
   * previous change to this settings page to take effect.
   */
  restart_required: boolean;
}

/** @format email */
export type EmailAddress = string;

export interface EmailRequest {
  email: EmailAddress;
}

export interface IdentityResponse {
  email: EmailAddress;
  email_verified: boolean;
  name: string;
}

export interface LaksProjectItem {
  latest_version?: string | null;
  name: string;
  /** @format int64 */
  total_downloads: number;
  uploaded_at?: string | null;
}

export interface LaksProjectListJson {
  meta: VersionMeta;
  projects: LaksProjectItem[];
}

export interface LoginRequest {
  email: EmailAddress;
  password: String;
}

export interface LoginResponse {
  access_token: string;
  token_type: string;
}

export interface Meta {
  'api-version': string;
}

export interface PackageFileJson {
  'core-metadata'?: Partial<Record<string, string>> | null;
  filename: string;
  hashes: Partial<Record<string, string>>;
  'requires-python'?: string | null;
  url: string;
  yanked?: boolean | string;
}

/**
 * An error response for the registry endpoints.
 * See [RFC 9457](https://datatracker.ietf.org/doc/html/rfc9457) for more details.
 * See [Simple Repository API](https://packaging.python.org/en/latest/specifications/simple-repository-api/#error-responses)
 */
export interface ProblemDetails {
  detail?: string | null;
  instance?: string | null;
  /**
   * @format int32
   * @min 0
   */
  status?: number | null;
  title?: string | null;
  type?: string | null;
}

export interface ProjectDetailsJson {
  files: PackageFileJson[];
  meta: Meta;
}

export interface ProjectDetailsLaksFileJson {
  filename: string;
  metadata: object;
}

export interface ProjectDetailsLaksJson {
  files: ProjectDetailsLaksFileJson[];
  project_name: string;
}

export interface ProjectItem {
  name: string;
}

export interface ProjectListJson {
  meta: SimpleApiMeta;
  projects: ProjectItem[];
}

export interface ProvidersResponse {
  github: boolean;
}

export interface Register {
  email: string;
  name: string;
  password: string;
}

export interface RegisterResponse {
  email: EmailAddress;
  name: string;
}

export interface ResetPasswordRequest {
  newPassword: string;
  token: string;
}

export interface SimpleApiMeta {
  'api-version': string;
}

export type String = string;

export interface TestConnectionResponse {
  message: string;
  success: boolean;
}

export interface TokenRequest {
  token: string;
}

export interface TokenResponse {
  allowedPackages?: string[] | null;
  /** @format date-time */
  createdAt: string;
  /** @format date-time */
  expiresAt?: string | null;
  /** @format uuid */
  id: string;
  /** @format date-time */
  lastUsedAt?: string | null;
  name: string;
  scopes: string[];
  tokenPrefix: string;
}

export interface UploadPayload {
  /** Optional client-provided Blake2b-256 checksum */
  blake2_256_digest?: string | null;
  /**
   * The package archive to upload
   * @format binary
   */
  content: File;
  /** Optional ASCII-armored GPG signature */
  gpg_signature?: string | null;
  /** Optional client-provided MD5 checksum */
  md5_digest?: string | null;
  /** The package name */
  name: string;
  /** Requires python */
  requires_python?: string | null;
  /** Optional client-provided SHA256 checksum */
  sha256_digest?: string | null;
  /** The package version */
  version: string;
}

export interface UserCreate {
  email: EmailAddress;
  is_admin: boolean;
  name: UserName;
  password: string;
}

/**
 * @minLength 1
 * @maxLength 64
 * @pattern ^[^:\p{C}]+$
 */
export type UserName = string;

export interface UserProfileUpdate {
  email?: EmailAddress | null;
  name?: UserName | null;
}

export interface UserUpdate {
  email?: EmailAddress | null;
  is_admin?: boolean | null;
  name?: UserName | null;
}

export interface VersionMeta {
  _version: string;
}

export interface YankReleaseRequest {
  reason?: string | null;
  yanked: boolean;
}
