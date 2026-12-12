-- Add migration script here

DROP TABLE IF EXISTS PackageFiles;
DROP TABLE IF EXISTS Packages;

CREATE TABLE packages (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    package_name TEXT NOT NULL, -- Display name (e.g., "My-Cool_Package")
    normalized_name TEXT NOT NULL UNIQUE, -- PEP 503 normalized (e.g., "my-cool-package")
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    updated_at DATETIME DEFAULT CURRENT_TIMESTAMP
);

-- Bump updated_at whenever a package is updated
CREATE TRIGGER trg_set_updated_at
AFTER UPDATE ON packages
FOR EACH ROW
WHEN NEW.updated_at IS OLD.updated_at -- prevent recursive updates (see PRAGMA recursive_triggers = ON/OFF)
BEGIN
    UPDATE packages SET updated_at = CURRENT_TIMESTAMP
    WHERE id = NEW.id;
END;

CREATE TABLE releases (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    package_id INTEGER NOT NULL,
    release_version TEXT NOT NULL, -- PEP 440 version string (e.g., "1.2.0rc1")
    summary TEXT,
    description_text TEXT,
    description_content_type TEXT, -- e.g., "text/markdown"
    author TEXT,
    author_email TEXT,
    license TEXT,
    requires_python TEXT, -- e.g., ">=3.10"
    is_yanked BOOLEAN NOT NULL DEFAULT 0,
    yanked_reason TEXT,
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY (package_id) REFERENCES packages(id) ON DELETE CASCADE,
    UNIQUE(package_id, release_version)
);

-- Bump package updated_at whenever a new release is uploaded
CREATE TRIGGER trg_release_insert_update_package
AFTER INSERT ON releases
BEGIN
    UPDATE packages
    SET updated_at = CURRENT_TIMESTAMP
    WHERE id = NEW.package_id;
END;

CREATE TABLE release_files (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    release_id INTEGER NOT NULL,
    file_name TEXT NOT NULL UNIQUE, -- e.g., "my_cool_package-1.2.0-py3-none-any.whl"
    package_type TEXT NOT NULL, -- "bdist_wheel" or "sdist"
    python_version TEXT NOT NULL, -- e.g., "py3", "cp311", "source"
    abi_tag TEXT, -- e.g., "none", "abi3", "cp311"
    platform_tag TEXT, -- e.g., "any", "manylinux_2_17_x86_64"
    size_bytes INTEGER NOT NULL,
    sha256_digest TEXT NOT NULL, -- Required by modern pip for hash-checking
    md5_digest TEXT, -- Legacy support
    storage_path TEXT NOT NULL, -- Relative path on disk or S3 object key
    has_metadata BOOLEAN NOT NULL DEFAULT 0, -- PEP 658 (.metadata file available)
    metadata_sha256 TEXT, -- PEP 658 metadata hash
    uploaded_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY (release_id) REFERENCES releases(id) ON DELETE CASCADE
);

-- Bump package updated_at whenever a release is modified (e.g., yanked)
CREATE TRIGGER trg_release_update_update_package
AFTER UPDATE ON releases
BEGIN
    UPDATE packages
    SET updated_at = CURRENT_TIMESTAMP
    WHERE id = NEW.package_id;
END;

CREATE INDEX idx_packages_normalized ON packages(normalized_name);
CREATE INDEX idx_releases_package_id ON releases(package_id);
CREATE INDEX idx_files_release_id ON release_files(release_id);

CREATE TABLE daily_file_downloads (
    file_id INTEGER NOT NULL,
    download_date DATE NOT NULL, -- Stored as 'YYYY-MM-DD'
    download_count INTEGER NOT NULL DEFAULT 1,
    PRIMARY KEY (file_id, download_date), -- Composite PK acts as a fast index
    FOREIGN KEY (file_id) REFERENCES release_files(id) ON DELETE CASCADE
) WITHOUT ROWID;
