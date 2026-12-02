-- san-1052: what a catalog push on a Sanshain tag says about a system, kept
-- in that sanshain-branch instead of the present day (`system_context`,
-- which only trunk pushes write). One row per branch and system, replaced on
-- every tagged push, deleted with the branch. Same columns as
-- `system_context`.
CREATE TABLE branch_system_context (
    branch_id INTEGER NOT NULL,
    system_name TEXT NOT NULL,
    owner_kind TEXT NULL,
    owner_name TEXT NULL,
    description TEXT NULL,
    source_location TEXT NULL,
    links_json TEXT NOT NULL,
    tags_json TEXT NOT NULL DEFAULT '[]',
    updated_at TEXT NOT NULL,
    PRIMARY KEY (branch_id, system_name),
    FOREIGN KEY (branch_id) REFERENCES sanshain_branches(id) ON DELETE CASCADE
);
