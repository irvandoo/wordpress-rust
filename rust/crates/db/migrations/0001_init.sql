-- Skema awal: pengguna, sesi, konten, taksonomi, komentar, media, redirect.
CREATE TABLE users (
    id            INTEGER PRIMARY KEY,
    login         TEXT NOT NULL UNIQUE COLLATE NOCASE,
    email         TEXT NOT NULL UNIQUE COLLATE NOCASE,
    password_hash TEXT NOT NULL,
    role          TEXT NOT NULL DEFAULT 'subscriber'
                  CHECK (role IN ('admin','editor','author','subscriber')),
    created_at    TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);

-- Token sesi disimpan sebagai hash SHA-256, bukan token mentah.
CREATE TABLE sessions (
    token_hash TEXT PRIMARY KEY,
    user_id    INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    expires_at INTEGER NOT NULL
);
CREATE INDEX sessions_expires ON sessions (expires_at);

CREATE TABLE posts (
    id           INTEGER PRIMARY KEY,
    kind         TEXT NOT NULL DEFAULT 'post' CHECK (kind IN ('post','page')),
    status       TEXT NOT NULL DEFAULT 'draft' CHECK (status IN ('draft','published','scheduled')),
    slug         TEXT NOT NULL,
    title        TEXT NOT NULL,
    body_md      TEXT NOT NULL DEFAULT '',
    body_html    TEXT NOT NULL DEFAULT '',
    author_id    INTEGER NOT NULL REFERENCES users(id),
    published_at TEXT,
    created_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
    updated_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
    UNIQUE (kind, slug)
);
CREATE INDEX posts_published ON posts (status, published_at DESC);

CREATE TABLE terms (
    id       INTEGER PRIMARY KEY,
    taxonomy TEXT NOT NULL CHECK (taxonomy IN ('category','tag')),
    slug     TEXT NOT NULL,
    name     TEXT NOT NULL,
    UNIQUE (taxonomy, slug)
);
CREATE TABLE post_terms (
    post_id INTEGER NOT NULL REFERENCES posts(id) ON DELETE CASCADE,
    term_id INTEGER NOT NULL REFERENCES terms(id) ON DELETE CASCADE,
    PRIMARY KEY (post_id, term_id)
);

CREATE TABLE comments (
    id         INTEGER PRIMARY KEY,
    post_id    INTEGER NOT NULL REFERENCES posts(id) ON DELETE CASCADE,
    author     TEXT NOT NULL,
    email      TEXT NOT NULL,
    body       TEXT NOT NULL,
    status     TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending','approved','spam')),
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);

CREATE TABLE media (
    id         INTEGER PRIMARY KEY,
    path       TEXT NOT NULL UNIQUE,
    mime       TEXT NOT NULL,
    alt        TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);

-- 301 redirect untuk menjaga SEO saat migrasi dari WordPress.
CREATE TABLE redirects (
    from_path TEXT PRIMARY KEY,
    to_path   TEXT NOT NULL,
    status    INTEGER NOT NULL DEFAULT 301
);

CREATE TABLE options (
    name  TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
