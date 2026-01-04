-- Add migration script here
CREATE TABLE IF NOT EXISTS cases (
    id SERIAL PRIMARY KEY,
    study_id TEXT NOT NULL,
    created_at TIMESTAMPTZ DEFAULT CURRENT_TIMESTAMP,
    full_data JSONB NOT NULL
);
