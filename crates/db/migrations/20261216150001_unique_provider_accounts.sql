CREATE UNIQUE INDEX idx_accounts_provider_account_id
    ON accounts(provider_id, account_id);
