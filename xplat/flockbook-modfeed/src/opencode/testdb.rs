//! Test-only helpers: OpenCode 2.5.1's table definitions as `.schema` prints them (copied without any data), so a
//! fixture database has the real columns. A fixture that invents its own columns passes while the real database
//! returns nothing: the message type is the column `session_message.type`, not a key of its JSON `data`.

pub const SCHEMA: &str = r#"
CREATE TABLE `session_v2` (
  `id` text PRIMARY KEY,
  `project_id` text NOT NULL,
  `workspace_id` text,
  `parent_id` text,
  `fork_session_id` text,
  `fork_boundary` text,
  `slug` text NOT NULL,
  `directory` text NOT NULL,
  `path` text,
  `title` text,
  `version` text NOT NULL,
  `share_url` text,
  `summary_additions` integer,
  `summary_deletions` integer,
  `summary_files` integer,
  `summary_diffs` text,
  `metadata` text,
  `cost` real DEFAULT 0 NOT NULL,
  `tokens_input` integer DEFAULT 0 NOT NULL,
  `tokens_output` integer DEFAULT 0 NOT NULL,
  `tokens_reasoning` integer DEFAULT 0 NOT NULL,
  `tokens_cache_read` integer DEFAULT 0 NOT NULL,
  `tokens_cache_write` integer DEFAULT 0 NOT NULL,
  `revert` text,
  `permission` text,
  `agent` text,
  `model` text,
  `time_created` integer NOT NULL,
  `time_updated` integer NOT NULL,
  `time_busy` integer,
  `time_idle` integer,
  `time_viewed` integer,
  `idle_outcome` text,
  `time_compacting` integer,
  `time_archived` integer,
  `time_suspended` integer,
  `resume_attempts` integer DEFAULT 0 NOT NULL
);
CREATE INDEX `session_v2_parent_time_updated_idx` ON `session_v2` (`parent_id`,`time_updated`);
CREATE TABLE `session_message` (
  `id` text PRIMARY KEY,
  `session_id` text NOT NULL,
  `type` text NOT NULL,
  `seq` integer NOT NULL,
  `time_created` integer NOT NULL,
  `time_updated` integer NOT NULL,
  `data` text NOT NULL
);
CREATE UNIQUE INDEX `session_message_session_seq_idx` ON `session_message` (`session_id`,`seq`);
CREATE TABLE `session_part` (
  `message_id` text NOT NULL,
  `session_id` text NOT NULL,
  `ordinal` integer NOT NULL,
  `type` text NOT NULL,
  `call_id` text,
  `time_created` integer NOT NULL,
  `time_updated` integer NOT NULL,
  `data` text NOT NULL,
  CONSTRAINT `session_part_pk` PRIMARY KEY(`message_id`, `ordinal`)
);
CREATE INDEX `session_part_session_message_idx` ON `session_part` (`session_id`,`message_id`,`ordinal`);
"#;

fn q(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

fn opt(v: Option<i64>) -> String {
    v.map(|n| n.to_string()).unwrap_or_else(|| "NULL".into())
}

#[allow(clippy::too_many_arguments)]
pub fn session(
    id: &str,
    parent: Option<&str>,
    dir: &str,
    created: i64,
    updated: i64,
    archived: Option<i64>,
    busy: Option<i64>,
    idle: Option<i64>,
    revert: Option<&str>,
) -> String {
    format!(
        "INSERT INTO session_v2 (id, project_id, slug, directory, version, time_created, time_updated, time_archived, time_busy, time_idle, revert, parent_id) VALUES ({}, 'prj', 'slug', {}, '2.5.1', {}, {}, {}, {}, {}, {}, {});\n",
        q(id),
        q(dir),
        created,
        updated,
        opt(archived),
        opt(busy),
        opt(idle),
        revert.map(q).unwrap_or_else(|| "NULL".into()),
        parent.map(q).unwrap_or_else(|| "NULL".into()),
    )
}

/// `ty` goes in the `type` column; `data` is the JSON blob WITHOUT a `type` key, as the real database stores it.
pub fn message(
    id: &str,
    sid: &str,
    ty: &str,
    seq: i64,
    created: i64,
    updated: i64,
    data: &str,
) -> String {
    format!(
        "INSERT INTO session_message (id, session_id, type, seq, time_created, time_updated, data) VALUES ({}, {}, {}, {}, {}, {}, {});\n",
        q(id),
        q(sid),
        q(ty),
        seq,
        created,
        updated,
        q(data)
    )
}

#[allow(clippy::too_many_arguments)]
pub fn part(
    msg: &str,
    sid: &str,
    ordinal: i64,
    ty: &str,
    call_id: Option<&str>,
    created: i64,
    updated: i64,
    data: &str,
) -> String {
    format!(
        "INSERT INTO session_part (message_id, session_id, ordinal, type, call_id, time_created, time_updated, data) VALUES ({}, {}, {}, {}, {}, {}, {}, {});\n",
        q(msg),
        q(sid),
        ordinal,
        q(ty),
        call_id.map(q).unwrap_or_else(|| "NULL".into()),
        created,
        updated,
        q(data)
    )
}
