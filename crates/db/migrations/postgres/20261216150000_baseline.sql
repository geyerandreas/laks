-- Postgres baseline schema. This mirrors the cumulative effect of the
-- sqlite baseline plus the sqlite-only `unique_provider_accounts` and
-- `api_tokens` migrations: there is no real historical Postgres deployment
-- to replay, so `api_tokens` is created directly in its final shape (no
-- legacy-data rename dance) and the provider/account unique index is
-- declared inline instead of as a separate follow-up migration.

CREATE TABLE users (
    id UUID PRIMARY KEY NOT NULL,
    name TEXT NOT NULL,
    email TEXT NOT NULL UNIQUE,
    email_verified BOOLEAN NOT NULL DEFAULT FALSE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    is_admin BOOLEAN NOT NULL DEFAULT FALSE
);

CREATE TABLE accounts (
    id UUID PRIMARY KEY NOT NULL,
    user_id UUID NOT NULL,
    account_id TEXT NOT NULL,
    provider_id TEXT NOT NULL,
    access_token TEXT,
    refresh_token TEXT,
    access_token_expires_at TIMESTAMPTZ,
    refresh_token_expires_at TIMESTAMPTZ,
    scope TEXT,
    id_token TEXT,
    password TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
);

CREATE TABLE sessions (
    id UUID PRIMARY KEY NOT NULL,
    user_id UUID NOT NULL,
    token TEXT NOT NULL UNIQUE,
    expires_at TIMESTAMPTZ NOT NULL,
    ip_address TEXT,
    user_agent TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
);

CREATE TABLE verifications (
    id UUID PRIMARY KEY NOT NULL,
    identifier TEXT NOT NULL,
    value TEXT NOT NULL,
    expires_at TIMESTAMPTZ NOT NULL,
    created_at TIMESTAMPTZ,
    updated_at TIMESTAMPTZ
);

CREATE TABLE api_tokens (
    id UUID PRIMARY KEY NOT NULL,
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    org_id TEXT,
    name TEXT NOT NULL,
    token_prefix TEXT NOT NULL,
    token_hash TEXT NOT NULL UNIQUE,
    scopes JSONB NOT NULL,
    allowed_packages JSONB,
    expires_at TIMESTAMPTZ,
    last_used_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE packages (
    id INTEGER GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    package_name TEXT NOT NULL,
    normalized_name TEXT NOT NULL UNIQUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE releases (
    id INTEGER GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    package_id INTEGER NOT NULL,
    release_version TEXT NOT NULL,
    summary TEXT,
    description_text TEXT,
    description_content_type TEXT,
    author TEXT,
    author_email TEXT,
    license TEXT,
    requires_python TEXT,
    is_yanked BOOLEAN NOT NULL DEFAULT FALSE,
    yanked_reason TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY (package_id) REFERENCES packages(id) ON DELETE CASCADE,
    UNIQUE(package_id, release_version)
);

CREATE TABLE release_files (
    id INTEGER GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    release_id INTEGER NOT NULL,
    file_name TEXT NOT NULL UNIQUE,
    package_type TEXT NOT NULL,
    python_version TEXT NOT NULL,
    abi_tag TEXT,
    platform_tag TEXT,
    size_bytes BIGINT NOT NULL,
    sha256_digest TEXT NOT NULL,
    md5_digest TEXT,
    storage_path TEXT NOT NULL,
    has_metadata BOOLEAN NOT NULL DEFAULT FALSE,
    metadata_sha256 TEXT,
    uploaded_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY (release_id) REFERENCES releases(id) ON DELETE CASCADE
);

CREATE TABLE daily_file_downloads (
    file_id INTEGER NOT NULL,
    download_date DATE NOT NULL,
    download_count INTEGER NOT NULL DEFAULT 1,
    PRIMARY KEY (file_id, download_date),
    FOREIGN KEY (file_id) REFERENCES release_files(id) ON DELETE CASCADE
);

CREATE INDEX idx_sessions_user_id ON sessions(user_id);
CREATE INDEX idx_accounts_user_id ON accounts(user_id);
CREATE UNIQUE INDEX idx_accounts_provider_account_id
    ON accounts(provider_id, account_id);
CREATE INDEX idx_verifications_identifier ON verifications(identifier);
CREATE INDEX idx_packages_normalized ON packages(normalized_name);
CREATE INDEX idx_releases_package_id ON releases(package_id);
CREATE INDEX idx_files_release_id ON release_files(release_id);
CREATE INDEX idx_api_tokens_user_id ON api_tokens(user_id);

-- Postgres `BEFORE UPDATE` triggers can mutate `NEW` directly, so (unlike
-- the sqlite `AFTER UPDATE ... WHEN NEW.updated_at IS OLD.updated_at`
-- re-update trick, which exists only to avoid infinite trigger recursion)
-- no recursion guard is needed here.
CREATE FUNCTION set_updated_at() RETURNS TRIGGER AS $$
BEGIN
    NEW.updated_at = CURRENT_TIMESTAMP;
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER trg_set_updated_at
BEFORE UPDATE ON packages
FOR EACH ROW
EXECUTE FUNCTION set_updated_at();

CREATE FUNCTION touch_package_on_release() RETURNS TRIGGER AS $$
BEGIN
    UPDATE packages SET updated_at = CURRENT_TIMESTAMP WHERE id = NEW.package_id;
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER trg_release_insert_update_package
AFTER INSERT ON releases
FOR EACH ROW
EXECUTE FUNCTION touch_package_on_release();

CREATE TRIGGER trg_release_update_update_package
AFTER UPDATE ON releases
FOR EACH ROW
EXECUTE FUNCTION touch_package_on_release();
