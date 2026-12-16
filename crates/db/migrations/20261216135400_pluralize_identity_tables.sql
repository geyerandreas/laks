ALTER TABLE "user" RENAME TO users;
ALTER TABLE session RENAME TO sessions;
ALTER TABLE account RENAME TO accounts;
ALTER TABLE verification RENAME TO verifications;
ALTER TABLE ApiTokens RENAME TO api_tokens;

DROP INDEX idx_session_user_id;
DROP INDEX idx_account_user_id;
DROP INDEX idx_verification_identifier;

CREATE INDEX idx_sessions_user_id ON sessions(user_id);
CREATE INDEX idx_accounts_user_id ON accounts(user_id);
CREATE INDEX idx_verifications_identifier ON verifications(identifier);
