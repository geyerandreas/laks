use chrono::Utc;
use laks_common::Version;
use laks_domain::NormalizedName;
use laks_entity::{daily_file_downloads, packages, prelude::*, release_files, releases};
use sea_orm::{
    ActiveValue::{NotSet, Set},
    ColumnTrait, EntityName, EntityTrait, ExprTrait, FromQueryResult, QueryFilter, QueryOrder,
    QuerySelect, RelationTrait, Select,
    sea_query::{Expr, Func, JoinType, OnConflict, Order, Query, SelectStatement},
};

use super::Database;
use crate::{
    error::ProjectDatabaseError,
    provider::RegistryStore,
    registry::{
        NewRelease, NewReleaseFile, Package, PackageFile, PackageSummary, RegistryFile, Release,
    },
};

#[derive(FromQueryResult)]
struct PackageRow {
    id: i32,
    name: String,
    normalized_name: String,
    created_at: String,
    updated_at: String,
}

impl From<PackageRow> for Package {
    fn from(row: PackageRow) -> Self {
        Self {
            id: row.id,
            name: row.name,
            normalized_name: NormalizedName::from_unchecked(row.normalized_name),
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

/// The API exposes timestamps as the text the database renders.
fn as_text<C: ColumnTrait>(column: C) -> Expr {
    Expr::col((column.entity_name(), column)).cast_as("text")
}

fn select_package(normalized_name: &str) -> Select<Packages> {
    Packages::find()
        .select_only()
        .column(packages::Column::Id)
        .column_as(packages::Column::PackageName, "name")
        .column(packages::Column::NormalizedName)
        .column_as(as_text(packages::Column::CreatedAt), "created_at")
        .column_as(as_text(packages::Column::UpdatedAt), "updated_at")
        .filter(packages::Column::NormalizedName.eq(normalized_name))
}

fn select_release() -> Select<Releases> {
    Releases::find()
        .select_only()
        .columns([
            releases::Column::Id,
            releases::Column::PackageId,
            releases::Column::ReleaseVersion,
            releases::Column::Summary,
            releases::Column::DescriptionText,
            releases::Column::DescriptionContentType,
            releases::Column::Author,
            releases::Column::AuthorEmail,
            releases::Column::License,
            releases::Column::RequiresPython,
            releases::Column::IsYanked,
            releases::Column::YankedReason,
        ])
        .column_as(as_text(releases::Column::CreatedAt), "created_at")
}

/// The file columns shared by [`PackageFile`] and [`RegistryFile`].
fn select_release_file() -> Select<ReleaseFiles> {
    ReleaseFiles::find()
        .select_only()
        .columns([
            release_files::Column::Id,
            release_files::Column::ReleaseId,
            release_files::Column::PackageType,
            release_files::Column::PythonVersion,
            release_files::Column::AbiTag,
            release_files::Column::PlatformTag,
            release_files::Column::SizeBytes,
            release_files::Column::Sha256Digest,
            release_files::Column::Md5Digest,
            release_files::Column::StoragePath,
            release_files::Column::HasMetadata,
            release_files::Column::MetadataSha256,
        ])
        .column_as(release_files::Column::FileName, "filename")
        .column_as(as_text(release_files::Column::UploadedAt), "uploaded_at")
}

/// A column of the most recently uploaded file of the package in the outer query.
fn latest_upload(column: Expr) -> SelectStatement {
    Query::select()
        .expr(column)
        .from(Releases.table_ref())
        .join(
            JoinType::InnerJoin,
            ReleaseFiles.table_ref(),
            Expr::col((ReleaseFiles, release_files::Column::ReleaseId))
                .equals((Releases, releases::Column::Id)),
        )
        .and_where(
            Expr::col((Releases, releases::Column::PackageId))
                .equals((Packages, packages::Column::Id)),
        )
        .order_by(
            (ReleaseFiles, release_files::Column::UploadedAt),
            Order::Desc,
        )
        .order_by((ReleaseFiles, release_files::Column::Id), Order::Desc)
        .limit(1)
        .to_owned()
}

fn total_downloads() -> SelectStatement {
    let sum = Func::sum(Expr::col((
        DailyFileDownloads,
        daily_file_downloads::Column::DownloadCount,
    )));
    Query::select()
        .expr(Func::coalesce([sum.into(), Expr::val(0_i64)]))
        .from(Releases.table_ref())
        .join(
            JoinType::InnerJoin,
            ReleaseFiles.table_ref(),
            Expr::col((ReleaseFiles, release_files::Column::ReleaseId))
                .equals((Releases, releases::Column::Id)),
        )
        .join(
            JoinType::InnerJoin,
            DailyFileDownloads.table_ref(),
            Expr::col((DailyFileDownloads, daily_file_downloads::Column::FileId))
                .equals((ReleaseFiles, release_files::Column::Id)),
        )
        .and_where(
            Expr::col((Releases, releases::Column::PackageId))
                .equals((Packages, packages::Column::Id)),
        )
        .to_owned()
}

fn subquery(statement: SelectStatement) -> Expr {
    Expr::SubQuery(None, Box::new(statement.into()))
}

fn missing_row() -> ProjectDatabaseError {
    crate::error::DatabaseError::NotFound.into()
}

#[async_trait::async_trait]
impl RegistryStore for Database {
    async fn get_package(
        &self,
        package_name: &NormalizedName,
    ) -> Result<Package, ProjectDatabaseError> {
        select_package(package_name.as_str())
            .into_model::<PackageRow>()
            .one(&self.db)
            .await
            .ok()
            .flatten()
            .map(Package::from)
            .ok_or_else(|| ProjectDatabaseError::ProjectNotFound(package_name.into()))
    }

    async fn get_package_files(
        &self,
        package_id: i32,
    ) -> Result<Vec<RegistryFile>, ProjectDatabaseError> {
        select_release_file()
            .columns([
                releases::Column::RequiresPython,
                releases::Column::ReleaseVersion,
                releases::Column::IsYanked,
                releases::Column::YankedReason,
                releases::Column::Summary,
                releases::Column::DescriptionText,
                releases::Column::DescriptionContentType,
                releases::Column::Author,
                releases::Column::AuthorEmail,
                releases::Column::License,
            ])
            .join(JoinType::InnerJoin, release_files::Relation::Releases.def())
            .filter(releases::Column::PackageId.eq(package_id))
            .order_by_desc(release_files::Column::UploadedAt)
            .order_by_asc(release_files::Column::FileName)
            .into_model::<RegistryFile>()
            .all(&self.db)
            .await
            .map_err(|_| ProjectDatabaseError::NoPackageFilesFound)
    }

    async fn get_packages(&self) -> Result<Vec<String>, ProjectDatabaseError> {
        Packages::find()
            .select_only()
            .column(packages::Column::PackageName)
            .order_by_asc(packages::Column::PackageName)
            .into_tuple::<String>()
            .all(&self.db)
            .await
            .map_err(|_| ProjectDatabaseError::NoPackagesFound)
    }

    async fn get_package_summaries(&self) -> Result<Vec<PackageSummary>, ProjectDatabaseError> {
        Packages::find()
            .select_only()
            .column_as(packages::Column::PackageName, "name")
            .column_as(
                subquery(latest_upload(Expr::col((
                    Releases,
                    releases::Column::ReleaseVersion,
                )))),
                "latest_version",
            )
            .column_as(
                subquery(latest_upload(as_text(release_files::Column::UploadedAt))),
                "uploaded_at",
            )
            .column_as(subquery(total_downloads()), "total_downloads")
            .order_by_asc(packages::Column::PackageName)
            .into_model::<PackageSummary>()
            .all(&self.db)
            .await
            .map_err(|_| ProjectDatabaseError::NoPackagesFound)
    }

    async fn add_package(&self, package_name: &str) -> Result<Package, ProjectDatabaseError> {
        let normalized_name = NormalizedName::new(package_name)?;
        Packages::insert(packages::ActiveModel {
            id: NotSet,
            package_name: Set(package_name.to_owned()),
            normalized_name: Set(normalized_name.as_str().to_owned()),
            ..Default::default()
        })
        .on_conflict(
            OnConflict::column(packages::Column::NormalizedName)
                .update_column(packages::Column::PackageName)
                .to_owned(),
        )
        .exec_without_returning(&self.db)
        .await?;
        select_package(normalized_name.as_str())
            .into_model::<PackageRow>()
            .one(&self.db)
            .await?
            .map(Package::from)
            .ok_or_else(missing_row)
    }

    async fn add_release(&self, release: NewRelease<'_>) -> Result<Release, ProjectDatabaseError> {
        let version = release.version.to_string();
        let owned = |value: Option<&str>| Set(value.map(str::to_owned));
        Releases::insert(releases::ActiveModel {
            package_id: Set(release.package_id),
            release_version: Set(version.clone()),
            summary: owned(release.summary),
            description_text: owned(release.description_text),
            description_content_type: owned(release.description_content_type),
            author: owned(release.author),
            author_email: owned(release.author_email),
            license: owned(release.license),
            requires_python: owned(release.requires_python),
            ..Default::default()
        })
        .on_conflict(
            OnConflict::columns([
                releases::Column::PackageId,
                releases::Column::ReleaseVersion,
            ])
            .update_columns([
                releases::Column::Summary,
                releases::Column::DescriptionText,
                releases::Column::DescriptionContentType,
                releases::Column::Author,
                releases::Column::AuthorEmail,
                releases::Column::License,
                releases::Column::RequiresPython,
            ])
            .to_owned(),
        )
        .exec_without_returning(&self.db)
        .await?;
        select_release()
            .filter(releases::Column::PackageId.eq(release.package_id))
            .filter(releases::Column::ReleaseVersion.eq(version))
            .into_model::<Release>()
            .one(&self.db)
            .await?
            .ok_or_else(missing_row)
    }

    async fn add_release_file(
        &self,
        file: NewReleaseFile<'_>,
    ) -> Result<PackageFile, ProjectDatabaseError> {
        let owned = |value: Option<&str>| Set(value.map(str::to_owned));
        ReleaseFiles::insert(release_files::ActiveModel {
            release_id: Set(file.release_id),
            file_name: Set(file.filename.to_owned()),
            package_type: Set(file.package_type.to_owned()),
            python_version: Set(file.python_version.to_owned()),
            abi_tag: owned(file.abi_tag),
            platform_tag: owned(file.platform_tag),
            size_bytes: Set(file.size_bytes),
            sha256_digest: Set(file.sha256_digest.to_owned()),
            md5_digest: owned(file.md5_digest),
            storage_path: Set(file.storage_path.to_owned()),
            has_metadata: Set(file.has_metadata),
            metadata_sha256: owned(file.metadata_sha256),
            ..Default::default()
        })
        .on_conflict(
            OnConflict::column(release_files::Column::FileName)
                .update_columns([
                    release_files::Column::ReleaseId,
                    release_files::Column::PackageType,
                    release_files::Column::PythonVersion,
                    release_files::Column::AbiTag,
                    release_files::Column::PlatformTag,
                    release_files::Column::SizeBytes,
                    release_files::Column::Sha256Digest,
                    release_files::Column::Md5Digest,
                    release_files::Column::StoragePath,
                    release_files::Column::HasMetadata,
                    release_files::Column::MetadataSha256,
                ])
                .to_owned(),
        )
        .exec_without_returning(&self.db)
        .await?;
        select_release_file()
            .column_as(release_files::Column::Sha256Digest, "sha256_hash")
            .column_as(release_files::Column::StoragePath, "file_path")
            .column_as(Expr::cust("NULL").cast_as("text"), "requires_python")
            .filter(release_files::Column::FileName.eq(file.filename))
            .into_model::<PackageFile>()
            .one(&self.db)
            .await?
            .ok_or_else(missing_row)
    }

    async fn add_package_file(
        &self,
        package_id: i32,
        filename: &str,
        version: &Version,
        requires_python: Option<&str>,
        sha256_hash: &str,
        file_path: &str,
    ) -> Result<PackageFile, ProjectDatabaseError> {
        let release = self
            .add_release(NewRelease {
                requires_python,
                ..NewRelease::new(package_id, version)
            })
            .await?;

        let (package_type, python_version) = if filename.ends_with(".tar.gz") {
            ("sdist", "source")
        } else {
            ("bdist_wheel", "py3")
        };

        self.add_release_file(NewReleaseFile {
            release_id: release.id,
            filename,
            package_type,
            python_version,
            abi_tag: None,
            platform_tag: None,
            size_bytes: 0,
            sha256_digest: sha256_hash,
            md5_digest: None,
            storage_path: file_path,
            has_metadata: false,
            metadata_sha256: None,
        })
        .await
    }

    async fn set_release_yanked(
        &self,
        package_id: i32,
        version: &str,
        yanked: bool,
        reason: Option<&str>,
    ) -> Result<bool, ProjectDatabaseError> {
        let reason = reason.filter(|_| yanked).map(str::to_owned);
        let result = Releases::update_many()
            .col_expr(releases::Column::IsYanked, Expr::value(yanked))
            .col_expr(releases::Column::YankedReason, Expr::value(reason))
            .filter(releases::Column::PackageId.eq(package_id))
            .filter(releases::Column::ReleaseVersion.eq(version))
            .exec(&self.db)
            .await?;
        Ok(result.rows_affected > 0)
    }

    async fn delete_release(
        &self,
        package_id: i32,
        version: &str,
    ) -> Result<bool, ProjectDatabaseError> {
        let result = Releases::delete_many()
            .filter(releases::Column::PackageId.eq(package_id))
            .filter(releases::Column::ReleaseVersion.eq(version))
            .exec(&self.db)
            .await?;
        Ok(result.rows_affected > 0)
    }

    async fn add_file_downloads(
        &self,
        file_id: i32,
        download_count: i64,
    ) -> Result<(), ProjectDatabaseError> {
        DailyFileDownloads::insert(daily_file_downloads::ActiveModel {
            file_id: Set(file_id),
            download_date: Set(Utc::now().date_naive()),
            download_count: Set(i32::try_from(download_count).unwrap_or(i32::MAX)),
        })
        .on_conflict(
            OnConflict::columns([
                daily_file_downloads::Column::FileId,
                daily_file_downloads::Column::DownloadDate,
            ])
            .do_nothing()
            .to_owned(),
        )
        .exec_without_returning(&self.db)
        .await?;
        Ok(())
    }
}
