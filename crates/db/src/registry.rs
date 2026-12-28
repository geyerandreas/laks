use crate::error::{ProjectDatabaseError, Result};
use laks_common::{NormalizedName, Version};
use laks_settings::database::DbPool;
use serde::Serialize;
use sqlx::prelude::FromRow;

#[derive(Debug, Serialize, FromRow)]
pub struct Package {
    pub id: i32,
    pub name: String,
    pub normalized_name: NormalizedName,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, FromRow)]
pub struct PackageSummary {
    pub name: String,
    pub latest_version: Option<String>,
    pub uploaded_at: Option<String>,
    pub total_downloads: i64,
}

#[derive(Debug, FromRow)]
pub struct Release {
    pub id: i32,
    pub package_id: i32,
    pub release_version: String,
    pub summary: Option<String>,
    pub description_text: Option<String>,
    pub description_content_type: Option<String>,
    pub author: Option<String>,
    pub author_email: Option<String>,
    pub license: Option<String>,
    pub requires_python: Option<String>,
    pub is_yanked: bool,
    pub yanked_reason: Option<String>,
    pub created_at: String,
}

#[derive(Debug, FromRow)]
pub struct PackageFile {
    pub id: i32,
    pub release_id: i32,
    pub filename: String,
    pub package_type: String,
    pub python_version: String,
    pub abi_tag: Option<String>,
    pub platform_tag: Option<String>,
    pub size_bytes: i64,
    pub sha256_digest: String,
    pub sha256_hash: String,
    pub md5_digest: Option<String>,
    pub storage_path: String,
    pub file_path: String,
    pub has_metadata: bool,
    pub metadata_sha256: Option<String>,
    pub uploaded_at: String,
    pub requires_python: Option<String>,
}

#[derive(Debug, FromRow)]
pub struct RegistryFile {
    pub id: i32,
    pub release_id: i32,
    pub filename: String,
    pub package_type: String,
    pub python_version: String,
    pub abi_tag: Option<String>,
    pub platform_tag: Option<String>,
    pub size_bytes: i64,
    pub sha256_digest: String,
    pub md5_digest: Option<String>,
    pub storage_path: String,
    pub has_metadata: bool,
    pub metadata_sha256: Option<String>,
    pub uploaded_at: String,
    pub requires_python: Option<String>,
    pub release_version: String,
    pub is_yanked: bool,
    pub yanked_reason: Option<String>,
    pub summary: Option<String>,
    pub description_text: Option<String>,
    pub description_content_type: Option<String>,
    pub author: Option<String>,
    pub author_email: Option<String>,
    pub license: Option<String>,
}

impl PackageFile {
    pub fn sha256_hash(&self) -> &str {
        &self.sha256_digest
    }

    pub fn file_path(&self) -> &str {
        &self.storage_path
    }
}

pub async fn get_package(
    pool: &DbPool,
    package_name: &NormalizedName,
) -> Result<Package, ProjectDatabaseError> {
    match pool {
        DbPool::Sqlite(pool) => sqlx::query_as::<_, Package>(
            "SELECT id, package_name AS name, normalized_name, created_at, updated_at
         FROM packages WHERE normalized_name = $1",
        )
        .bind(&package_name)
        .fetch_one(pool)
        .await
        .map_err(|_| ProjectDatabaseError::ProjectNotFound(package_name.into())),
        DbPool::Postgres(pool) => sqlx::query_as::<_, Package>(
            "SELECT id, package_name AS name, normalized_name,
                created_at::text AS created_at, updated_at::text AS updated_at
         FROM packages WHERE normalized_name = $1",
        )
        .bind(&package_name)
        .fetch_one(pool)
        .await
        .map_err(|_| ProjectDatabaseError::ProjectNotFound(package_name.into())),
    }
}

pub async fn get_package_files(
    pool: &DbPool,
    package_id: i32,
) -> Result<Vec<RegistryFile>, ProjectDatabaseError> {
    match pool {
        DbPool::Sqlite(pool) => sqlx::query_as(
            "SELECT rf.id, rf.release_id, rf.file_name AS filename,
                rf.package_type, rf.python_version, rf.abi_tag, rf.platform_tag,
                rf.size_bytes, rf.sha256_digest, rf.sha256_digest AS sha256_hash,
                rf.md5_digest, rf.storage_path, rf.storage_path AS file_path,
                rf.has_metadata, rf.metadata_sha256, rf.uploaded_at,
                r.requires_python, r.release_version, r.is_yanked, r.yanked_reason,
                r.summary, r.description_text, r.description_content_type,
                r.author, r.author_email, r.license
         FROM release_files rf
         JOIN releases r ON r.id = rf.release_id
         WHERE r.package_id = $1
         ORDER BY rf.uploaded_at DESC, rf.file_name",
        )
        .bind(package_id)
        .fetch_all(pool)
        .await
        .map_err(|_| ProjectDatabaseError::NoPackageFilesFound),
        DbPool::Postgres(pool) => sqlx::query_as(
            "SELECT rf.id, rf.release_id, rf.file_name AS filename,
                rf.package_type, rf.python_version, rf.abi_tag, rf.platform_tag,
                rf.size_bytes, rf.sha256_digest, rf.sha256_digest AS sha256_hash,
                rf.md5_digest, rf.storage_path, rf.storage_path AS file_path,
                rf.has_metadata, rf.metadata_sha256, rf.uploaded_at::text AS uploaded_at,
                r.requires_python, r.release_version, r.is_yanked, r.yanked_reason,
                r.summary, r.description_text, r.description_content_type,
                r.author, r.author_email, r.license
         FROM release_files rf
         JOIN releases r ON r.id = rf.release_id
         WHERE r.package_id = $1
         ORDER BY rf.uploaded_at DESC, rf.file_name",
        )
        .bind(package_id)
        .fetch_all(pool)
        .await
        .map_err(|_| ProjectDatabaseError::NoPackageFilesFound),
    }
}

pub async fn get_packages(pool: &DbPool) -> Result<Vec<String>, ProjectDatabaseError> {
    match pool {
        DbPool::Sqlite(pool) => {
            sqlx::query_scalar("SELECT package_name FROM packages ORDER BY package_name ASC")
                .fetch_all(pool)
                .await
                .map_err(|_| ProjectDatabaseError::NoPackagesFound)
        }
        DbPool::Postgres(pool) => {
            sqlx::query_scalar("SELECT package_name FROM packages ORDER BY package_name ASC")
                .fetch_all(pool)
                .await
                .map_err(|_| ProjectDatabaseError::NoPackagesFound)
        }
    }
}

pub async fn get_package_summaries(
    pool: &DbPool,
) -> Result<Vec<PackageSummary>, ProjectDatabaseError> {
    match pool {
        DbPool::Sqlite(pool) => sqlx::query_as(
            "SELECT p.package_name AS name,
                (
                    SELECT r.release_version
                    FROM releases r
                    JOIN release_files rf ON rf.release_id = r.id
                    WHERE r.package_id = p.id
                    ORDER BY rf.uploaded_at DESC, rf.id DESC
                    LIMIT 1
                ) AS latest_version,
                (
                    SELECT rf.uploaded_at
                    FROM releases r
                    JOIN release_files rf ON rf.release_id = r.id
                    WHERE r.package_id = p.id
                    ORDER BY rf.uploaded_at DESC, rf.id DESC
                    LIMIT 1
                ) AS uploaded_at,
                (
                    SELECT COALESCE(SUM(d.download_count), 0)
                    FROM releases r
                    JOIN release_files rf ON rf.release_id = r.id
                    JOIN daily_file_downloads d ON d.file_id = rf.id
                    WHERE r.package_id = p.id
                ) AS total_downloads
         FROM packages p
         ORDER BY p.package_name ASC",
        )
        .fetch_all(pool)
        .await
        .map_err(|_| ProjectDatabaseError::NoPackagesFound),
        DbPool::Postgres(pool) => sqlx::query_as(
            "SELECT p.package_name AS name,
                (
                    SELECT r.release_version
                    FROM releases r
                    JOIN release_files rf ON rf.release_id = r.id
                    WHERE r.package_id = p.id
                    ORDER BY rf.uploaded_at DESC, rf.id DESC
                    LIMIT 1
                ) AS latest_version,
                (
                    SELECT rf.uploaded_at::text
                    FROM releases r
                    JOIN release_files rf ON rf.release_id = r.id
                    WHERE r.package_id = p.id
                    ORDER BY rf.uploaded_at DESC, rf.id DESC
                    LIMIT 1
                ) AS uploaded_at,
                (
                    SELECT COALESCE(SUM(d.download_count), 0)
                    FROM releases r
                    JOIN release_files rf ON rf.release_id = r.id
                    JOIN daily_file_downloads d ON d.file_id = rf.id
                    WHERE r.package_id = p.id
                ) AS total_downloads
         FROM packages p
         ORDER BY p.package_name ASC",
        )
        .fetch_all(pool)
        .await
        .map_err(|_| ProjectDatabaseError::NoPackagesFound),
    }
}

pub async fn add_package(
    pool: &DbPool,
    package_name: &str,
) -> Result<Package, ProjectDatabaseError> {
    let normalized_name = NormalizedName::new(package_name)?;
    match pool {
        DbPool::Sqlite(pool) => {
            let result = sqlx::query_as(
                "INSERT INTO packages (package_name, normalized_name)
        VALUES ($1, $2)
        ON CONFLICT(normalized_name) DO UPDATE SET package_name = excluded.package_name
        RETURNING id, package_name AS name, normalized_name, created_at, updated_at",
            )
            .bind(package_name)
            .bind(normalized_name.as_str())
            .fetch_one(pool)
            .await?;
            Ok(result)
        }
        DbPool::Postgres(pool) => {
            let result = sqlx::query_as(
                "INSERT INTO packages (package_name, normalized_name)
        VALUES ($1, $2)
        ON CONFLICT(normalized_name) DO UPDATE SET package_name = excluded.package_name
        RETURNING id, package_name AS name, created_at::text AS created_at,
                  updated_at::text AS updated_at, normalized_name",
            )
            .bind(package_name)
            .bind(normalized_name.as_str())
            .fetch_one(pool)
            .await?;
            Ok(result)
        }
    }
}

pub async fn add_release(
    pool: &DbPool,
    package_id: i32,
    version: &Version,
    summary: Option<&str>,
    description_text: Option<&str>,
    description_content_type: Option<&str>,
    author: Option<&str>,
    author_email: Option<&str>,
    license: Option<&str>,
    requires_python: Option<&str>,
) -> Result<Release, ProjectDatabaseError> {
    match pool {
        DbPool::Sqlite(pool) => sqlx::query_as(
            "INSERT INTO releases
            (package_id, release_version, summary, description_text,
             description_content_type, author, author_email, license, requires_python)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
         ON CONFLICT(package_id, release_version) DO UPDATE SET
            summary = excluded.summary,
            description_text = excluded.description_text,
            description_content_type = excluded.description_content_type,
            author = excluded.author,
            author_email = excluded.author_email,
            license = excluded.license,
            requires_python = excluded.requires_python
         RETURNING *",
        )
        .bind(package_id)
        .bind(version)
        .bind(summary)
        .bind(description_text)
        .bind(description_content_type)
        .bind(author)
        .bind(author_email)
        .bind(license)
        .bind(requires_python)
        .fetch_one(pool)
        .await
        .map_err(ProjectDatabaseError::from),
        DbPool::Postgres(pool) => sqlx::query_as(
            "INSERT INTO releases
            (package_id, release_version, summary, description_text,
             description_content_type, author, author_email, license, requires_python)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
         ON CONFLICT(package_id, release_version) DO UPDATE SET
            summary = excluded.summary,
            description_text = excluded.description_text,
            description_content_type = excluded.description_content_type,
            author = excluded.author,
            author_email = excluded.author_email,
            license = excluded.license,
            requires_python = excluded.requires_python
         RETURNING id, package_id, release_version, summary, description_text,
                   description_content_type, author, author_email, license,
                   requires_python, is_yanked, yanked_reason, created_at::text AS created_at",
        )
        .bind(package_id)
        .bind(version)
        .bind(summary)
        .bind(description_text)
        .bind(description_content_type)
        .bind(author)
        .bind(author_email)
        .bind(license)
        .bind(requires_python)
        .fetch_one(pool)
        .await
        .map_err(ProjectDatabaseError::from),
    }
}

pub async fn add_release_file(
    pool: &DbPool,
    release_id: i32,
    filename: &str,
    package_type: &str,
    python_version: &str,
    abi_tag: Option<&str>,
    platform_tag: Option<&str>,
    size_bytes: i64,
    sha256_digest: &str,
    md5_digest: Option<&str>,
    storage_path: &str,
    has_metadata: bool,
    metadata_sha256: Option<&str>,
) -> Result<PackageFile, ProjectDatabaseError> {
    match pool {
        DbPool::Sqlite(pool) => sqlx::query_as(
            "INSERT INTO release_files
            (release_id, file_name, package_type, python_version, abi_tag, platform_tag,
             size_bytes, sha256_digest, md5_digest, storage_path, has_metadata, metadata_sha256)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
         ON CONFLICT(file_name) DO UPDATE SET
            release_id = excluded.release_id,
            package_type = excluded.package_type,
            python_version = excluded.python_version,
            abi_tag = excluded.abi_tag,
            platform_tag = excluded.platform_tag,
            size_bytes = excluded.size_bytes,
            sha256_digest = excluded.sha256_digest,
            md5_digest = excluded.md5_digest,
            storage_path = excluded.storage_path,
            has_metadata = excluded.has_metadata,
            metadata_sha256 = excluded.metadata_sha256
         RETURNING id, release_id, file_name AS filename,
                   package_type, python_version, abi_tag, platform_tag, size_bytes,
                   sha256_digest, sha256_digest AS sha256_hash, md5_digest,
                   storage_path, storage_path AS file_path, has_metadata,
                   metadata_sha256, uploaded_at,
                   NULL AS requires_python",
        )
        .bind(release_id)
        .bind(filename)
        .bind(package_type)
        .bind(python_version)
        .bind(abi_tag)
        .bind(platform_tag)
        .bind(size_bytes)
        .bind(sha256_digest)
        .bind(md5_digest)
        .bind(storage_path)
        .bind(has_metadata)
        .bind(metadata_sha256)
        .fetch_one(pool)
        .await
        .map_err(ProjectDatabaseError::from),
        DbPool::Postgres(pool) => sqlx::query_as(
            "INSERT INTO release_files
            (release_id, file_name, package_type, python_version, abi_tag, platform_tag,
             size_bytes, sha256_digest, md5_digest, storage_path, has_metadata, metadata_sha256)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
         ON CONFLICT(file_name) DO UPDATE SET
            release_id = excluded.release_id,
            package_type = excluded.package_type,
            python_version = excluded.python_version,
            abi_tag = excluded.abi_tag,
            platform_tag = excluded.platform_tag,
            size_bytes = excluded.size_bytes,
            sha256_digest = excluded.sha256_digest,
            md5_digest = excluded.md5_digest,
            storage_path = excluded.storage_path,
            has_metadata = excluded.has_metadata,
            metadata_sha256 = excluded.metadata_sha256
         RETURNING id, release_id, file_name AS filename,
                   package_type, python_version, abi_tag, platform_tag, size_bytes,
                   sha256_digest, sha256_digest AS sha256_hash, md5_digest,
                   storage_path, storage_path AS file_path, has_metadata,
                   metadata_sha256, uploaded_at::text AS uploaded_at,
                   NULL::text AS requires_python",
        )
        .bind(release_id)
        .bind(filename)
        .bind(package_type)
        .bind(python_version)
        .bind(abi_tag)
        .bind(platform_tag)
        .bind(size_bytes)
        .bind(sha256_digest)
        .bind(md5_digest)
        .bind(storage_path)
        .bind(has_metadata)
        .bind(metadata_sha256)
        .fetch_one(pool)
        .await
        .map_err(ProjectDatabaseError::from),
    }
}

pub async fn add_package_file(
    pool: &DbPool,
    package_id: i32,
    filename: &str,
    version: &Version,
    requires_python: Option<&str>,
    sha256_hash: &str,
    file_path: &str,
) -> Result<PackageFile, ProjectDatabaseError> {
    let release = add_release(
        pool,
        package_id,
        version,
        None,
        None,
        None,
        None,
        None,
        None,
        requires_python,
    )
    .await?;

    let (package_type, python_version) = if filename.ends_with(".tar.gz") {
        ("sdist", "source")
    } else {
        ("bdist_wheel", "py3")
    };

    add_release_file(
        pool,
        release.id,
        filename,
        package_type,
        python_version,
        None,
        None,
        0,
        sha256_hash,
        None,
        file_path,
        false,
        None,
    )
    .await
}

pub async fn set_release_yanked(
    pool: &DbPool,
    package_id: i32,
    version: &str,
    yanked: bool,
    reason: Option<&str>,
) -> Result<bool, ProjectDatabaseError> {
    match pool {
        DbPool::Sqlite(pool) => sqlx::query(
            "UPDATE releases
             SET is_yanked = $3, yanked_reason = $4
             WHERE package_id = $1 AND release_version = $2",
        )
        .bind(package_id)
        .bind(version)
        .bind(yanked)
        .bind(if yanked { reason } else { None })
        .execute(pool)
        .await
        .map(|result| result.rows_affected() > 0)
        .map_err(ProjectDatabaseError::from),
        DbPool::Postgres(pool) => sqlx::query(
            "UPDATE releases
             SET is_yanked = $3, yanked_reason = $4
             WHERE package_id = $1 AND release_version = $2",
        )
        .bind(package_id)
        .bind(version)
        .bind(yanked)
        .bind(if yanked { reason } else { None })
        .execute(pool)
        .await
        .map(|result| result.rows_affected() > 0)
        .map_err(ProjectDatabaseError::from),
    }
}

pub async fn delete_release(
    pool: &DbPool,
    package_id: i32,
    version: &str,
) -> Result<bool, ProjectDatabaseError> {
    match pool {
        DbPool::Sqlite(pool) => {
            sqlx::query("DELETE FROM releases WHERE package_id = $1 AND release_version = $2")
                .bind(package_id)
                .bind(version)
                .execute(pool)
                .await
                .map(|result| result.rows_affected() > 0)
                .map_err(ProjectDatabaseError::from)
        }
        DbPool::Postgres(pool) => {
            sqlx::query("DELETE FROM releases WHERE package_id = $1 AND release_version = $2")
                .bind(package_id)
                .bind(version)
                .execute(pool)
                .await
                .map(|result| result.rows_affected() > 0)
                .map_err(ProjectDatabaseError::from)
        }
    }
}
