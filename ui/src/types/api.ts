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

export interface ChangePasswordRequest {
  currentPassword: string;
  newPassword: string;
}

/** @format email */
export type EmailAddress = string;

export interface EmailRequest {
  email: string;
}

export interface IdentityResponse {
  email: EmailAddress;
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
  email: string;
  password: string;
}

export interface LoginResponse {
  access_token: string;
  token_type: string;
}

export interface Meta {
  'api-version': string;
}

export interface PackageFileJson {
  filename: string;
  hashes: Partial<Record<string, string>>;
  'requires-python'?: string | null;
  url: string;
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
  meta: VersionMeta;
  projects: ProjectItem[];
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

export interface TokenRequest {
  token: string;
}

export interface UploadPayload {
  /**
   * The package archive to upload
   * @format binary
   */
  content: File;
  /** The package name */
  name: string;
  /** Requires python */
  requires_python?: string | null;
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

export interface UserPublic {
  email: EmailAddress;
  id: string;
  name: string;
}

export interface UserUpdate {
  email?: EmailAddress | null;
  is_admin?: boolean | null;
  name?: UserName | null;
}

export interface VersionMeta {
  _version: string;
}
