mod normalized_name;
mod sha;

pub use normalized_name::NormalizedName;
pub use normalized_name::NormalizedNameError;
pub use sha::Sha256Digest;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PackageOrigin {
    /// Uploaded directly via twine / uv publish / UI
    Local,
    /// Mirrored/cached from an upstream Simple API (e.g. pypi.org)
    UpstreamProxy {
        upstream_url: url::Url,
        etag: Option<String>,
        last_serial: Option<i64>,
        synced_at: time::OffsetDateTime,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProjectStatus {
    Active,
    Archived,
    Deprecated,
    Quarantined,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DistributionKind {
    Wheel, // bdist_wheel
    Sdist, // sdist
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CacheState {
    /// Only metadata indexed; blob fetched lazily on first download
    RemoteOnly { source_url: url::Url },
    /// Present in local content-addressed storage
    Cached {
        local_key: String,
        last_accessed_at: time::OffsetDateTime,
    },
    /// Authoritative local upload (never evicted by cache GC)
    PinnedLocal { local_key: String },
}

#[derive(Clone, Debug)]
pub enum YankState {
    Active,
    Yanked { reason: Option<String> },
}

pub struct Artifact {
    pub filename: String,
    pub version: String,
    pub kind: DistributionKind,
    pub size_bytes: u64,
    pub sha256: Sha256Digest,
    pub requires_python: Option<String>,
    pub core_metadata_sha256: Option<Sha256Digest>,
    pub upload_time: time::OffsetDateTime,
    pub yank: YankState,
    pub cache: CacheState,
}

pub struct ProjectAggregate {
    pub name: NormalizedName,
    pub display_name: String,
    pub origin: PackageOrigin,
    pub status: ProjectStatus,
    pub artifacts: Vec<Artifact>,
}
