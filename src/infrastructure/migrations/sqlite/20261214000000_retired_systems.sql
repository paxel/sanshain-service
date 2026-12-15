-- san-1075: systems an administrator retired, by name (both roles: the
-- Producer and the Consumer of that name). A retired system answers calls
-- that change nothing and refuses every change (409 `system_retired`). The
-- row goes on un-retire, when the name loses its last role, and on a nuke.
CREATE TABLE retired_systems (
    name TEXT PRIMARY KEY NOT NULL,
    retired_at TEXT NOT NULL,
    retired_by TEXT NOT NULL
);
