use sea_orm_migration::prelude::*;

#[derive(Iden, Copy, Clone)]
pub enum UserIden {
    #[iden = "users"]
    Table,
    Id,
    Name,
    Email,
    EmailVerified,
    CreatedAt,
    UpdatedAt,
    IsAdmin,
}

#[derive(Iden, Copy, Clone)]
pub enum AccountIden {
    #[iden = "accounts"]
    Table,
    Id,
    UserId,
    AccountId,
    ProviderId,
    AccessToken,
    RefreshToken,
    AccessTokenExpiresAt,
    RefreshTokenExpiresAt,
    Scope,
    IdToken,
    Password,
    CreatedAt,
    UpdatedAt,
}

#[derive(Iden, Copy, Clone)]
pub enum SessionIden {
    #[iden = "sessions"]
    Table,
    Id,
    UserId,
    Token,
    ExpiresAt,
    IpAddress,
    UserAgent,
    CreatedAt,
    UpdatedAt,
}

#[derive(Iden, Copy, Clone)]
pub enum VerificationIden {
    #[iden = "verifications"]
    Table,
    Id,
    Identifier,
    Value,
    ExpiresAt,
    CreatedAt,
    UpdatedAt,
}

#[derive(Iden, Copy, Clone)]
pub enum ApiTokenIden {
    #[iden = "api_tokens"]
    Table,
    Id,
    UserId,
    OrgId,
    Name,
    TokenPrefix,
    TokenHash,
    Scopes,
    AllowedPackages,
    ExpiresAt,
    LastUsedAt,
    CreatedAt,
}

#[derive(Iden, Copy, Clone)]
pub enum PackageIden {
    #[iden = "packages"]
    Table,
    Id,
    PackageName,
    NormalizedName,
    CreatedAt,
    UpdatedAt,
}

#[derive(Iden, Copy, Clone)]
pub enum ReleaseIden {
    #[iden = "releases"]
    Table,
    Id,
    PackageId,
    ReleaseVersion,
    Summary,
    DescriptionText,
    DescriptionContentType,
    Author,
    AuthorEmail,
    License,
    RequiresPython,
    IsYanked,
    YankedReason,
    CreatedAt,
}

#[derive(Iden, Copy, Clone)]
pub enum ReleaseFileIden {
    #[iden = "release_files"]
    Table,
    Id,
    ReleaseId,
    FileName,
    PackageType,
    PythonVersion,
    AbiTag,
    PlatformTag,
    SizeBytes,
    Sha256Digest,
    Md5Digest,
    StoragePath,
    HasMetadata,
    MetadataSha256,
    UploadedAt,
}

#[derive(Iden, Copy, Clone)]
pub enum DailyFileDownloadIden {
    #[iden = "daily_file_downloads"]
    Table,
    FileId,
    DownloadDate,
    DownloadCount,
}

#[derive(Iden, Copy, Clone)]
pub enum EmailVerificationTokenIden {
    #[iden = "email_verification_tokens"]
    Table,
    Id,
    UserId,
    Email,
    TokenHash,
    ExpiresAt,
    UsedAt,
    CreatedAt,
}

#[derive(Iden, Copy, Clone)]
pub enum EmailOutboxIden {
    #[iden = "email_outbox"]
    Table,
    Id,
    Payload,
    IdempotencyKey,
    Status,
    AttemptCount,
    NextAttemptAt,
    ProcessedAt,
    LastError,
    LockedUntil,
    CreatedAt,
}
