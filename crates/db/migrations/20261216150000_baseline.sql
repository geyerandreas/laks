CREATE TABLE users (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL,
    email TEXT NOT NULL UNIQUE,
    email_verified BOOLEAN NOT NULL DEFAULT FALSE,
    image TEXT,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    is_admin BOOLEAN NOT NULL DEFAULT FALSE CHECK (is_admin IN (0, 1))
);

CREATE TABLE accounts (
    id TEXT PRIMARY KEY NOT NULL,
    user_id TEXT NOT NULL,
    account_id TEXT NOT NULL,
    provider_id TEXT NOT NULL,
    access_token TEXT,
    refresh_token TEXT,
    access_token_expires_at DATETIME,
    refresh_token_expires_at DATETIME,
    scope TEXT,
    id_token TEXT,
    password TEXT,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
);

CREATE TABLE sessions (
    id TEXT PRIMARY KEY NOT NULL,
    user_id TEXT NOT NULL,
    token TEXT NOT NULL UNIQUE,
    expires_at DATETIME NOT NULL,
    ip_address TEXT,
    user_agent TEXT,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
);

CREATE TABLE verifications (
    id TEXT PRIMARY KEY NOT NULL,
    identifier TEXT NOT NULL,
    value TEXT NOT NULL,
    expires_at DATETIME NOT NULL,
    created_at DATETIME,
    updated_at DATETIME
);

CREATE TABLE api_tokens (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id TEXT NOT NULL,
    token_hash TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
);

CREATE TABLE packages (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    package_name TEXT NOT NULL,
    normalized_name TEXT NOT NULL UNIQUE,
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    updated_at DATETIME DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE releases (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    package_id INTEGER NOT NULL,
    release_version TEXT NOT NULL,
    summary TEXT,
    description_text TEXT,
    description_content_type TEXT,
    author TEXT,
    author_email TEXT,
    license TEXT,
    requires_python TEXT,
    is_yanked BOOLEAN NOT NULL DEFAULT 0,
    yanked_reason TEXT,
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY (package_id) REFERENCES packages(id) ON DELETE CASCADE,
    UNIQUE(package_id, release_version)
);

CREATE TABLE release_files (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    release_id INTEGER NOT NULL,
    file_name TEXT NOT NULL UNIQUE,
    package_type TEXT NOT NULL,
    python_version TEXT NOT NULL,
    abi_tag TEXT,
    platform_tag TEXT,
    size_bytes INTEGER NOT NULL,
    sha256_digest TEXT NOT NULL,
    md5_digest TEXT,
    storage_path TEXT NOT NULL,
    has_metadata BOOLEAN NOT NULL DEFAULT 0,
    metadata_sha256 TEXT,
    uploaded_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY (release_id) REFERENCES releases(id) ON DELETE CASCADE
);

CREATE TABLE daily_file_downloads (
    file_id INTEGER NOT NULL,
    download_date DATE NOT NULL,
    download_count INTEGER NOT NULL DEFAULT 1,
    PRIMARY KEY (file_id, download_date),
    FOREIGN KEY (file_id) REFERENCES release_files(id) ON DELETE CASCADE
) WITHOUT ROWID;

CREATE INDEX idx_sessions_user_id ON sessions(user_id);
CREATE INDEX idx_accounts_user_id ON accounts(user_id);
CREATE INDEX idx_verifications_identifier ON verifications(identifier);
CREATE INDEX idx_packages_normalized ON packages(normalized_name);
CREATE INDEX idx_releases_package_id ON releases(package_id);
CREATE INDEX idx_files_release_id ON release_files(release_id);

CREATE TRIGGER trg_set_updated_at
AFTER UPDATE ON packages
FOR EACH ROW
WHEN NEW.updated_at IS OLD.updated_at
BEGIN
    UPDATE packages SET updated_at = CURRENT_TIMESTAMP
    WHERE id = NEW.id;
END;

CREATE TRIGGER trg_release_insert_update_package
AFTER INSERT ON releases
BEGIN
    UPDATE packages
    SET updated_at = CURRENT_TIMESTAMP
    WHERE id = NEW.package_id;
END;

CREATE TRIGGER trg_release_update_update_package
AFTER UPDATE ON releases
BEGIN
    UPDATE packages
    SET updated_at = CURRENT_TIMESTAMP
    WHERE id = NEW.package_id;
END;
