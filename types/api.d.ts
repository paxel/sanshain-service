// The JSON shapes of the service that more than one page script reads. A field is optional or
// nullable here where the scripts guard it; the authority for each shape is the Rust type or
// handler named beside it. These are global declarations: this file has no import or export.

/** The signed-in user, as `GET /auth/me` answers (`src/presentation/handlers/auth.rs`). */
interface SanshainUser {
  id?: number;
  username: string;
  display_name?: string | null;
  gravatar_hash?: string | null;
  approved?: boolean;
  is_root?: boolean;
  roles?: string[];
  permissions?: string[];
  /** The Producers this user maintains. */
  maintains?: string[];
  /** The Products whose members this user may edit. */
  maintains_products?: string[];
  sign_in?: string;
  display_name_editable?: boolean;
  own_gravatar?: boolean;
  gravatar_enabled?: boolean;
}

/** What an avatar and a person's label are drawn from: a user, or a row that names one. */
interface PersonLike {
  username?: string | null;
  display_name?: string | null;
  gravatar_hash?: string | null;
}

/** `SystemOwner` in `src/domain/models.rs`. */
interface SystemOwner {
  kind: string;
  name: string;
}

/** `SystemLink` in `src/domain/models.rs`. */
interface SystemLink {
  url: string;
  title: string;
  type?: string | null;
  icon?: string | null;
}

/** `SystemContext` in `src/domain/models.rs`: what a system's catalog-info said about it. */
interface SystemContext {
  owner?: SystemOwner | null;
  description?: string | null;
  source_location?: string | null;
  links?: SystemLink[] | null;
  tags?: string[] | null;
}

/** `VersionOrigin` in `src/domain/models.rs`: what the providing build said about a version. */
interface VersionOrigin {
  build_url?: string | null;
  change_url?: string | null;
  tickets?: string[] | null;
  note?: string | null;
  trunk_build?: boolean;
  git_branch?: string | null;
  git_target_branch?: string | null;
  /** What the branch naming patterns read, computed when shown (san-1029). */
  branch_reading?: { kind?: string | null; target?: string | null } | null;
}

/** `Annotation` in `src/domain/models.rs`. */
interface Annotation {
  name: string;
  value: string;
}

/** `GET /version`. */
interface VersionInfo {
  version: string;
  instance_id: string;
}

/** `ProducerVersionInfo` in `src/domain/models.rs`: one entry of a Producer's version line. */
interface ProducerVersionInfo {
  api_type: string;
  version: string;
  stability: string;
  content_hash?: string;
  provided_by?: string;
  created_at?: string;
  updated_at?: string;
  last_required_at?: string | null;
  endpoint_count?: number;
  origin?: VersionOrigin | null;
  annotations?: Annotation[] | null;
  expires_at?: string | null;
  trunk_provided_at?: string | null;
  /** The version of the same line it descends from (san-1073); only the admin list has it. */
  ancestor?: string | null;
}

/** `ProducerSummary` in `src/domain/models.rs`: a Producer as `GET /admin/producers` lists it. */
interface ProducerSummary {
  name: string;
  versions?: ProducerVersionInfo[];
  is_favorite?: boolean;
  icon?: string | null;
  domain?: string | null;
  external?: boolean;
}

/** `UserFavoritesResponse` in `src/domain/models.rs`. */
interface UserFavorites {
  services?: string[];
  clients?: string[];
}

/** `DiffLine` in `src/application/text_diff.rs`. */
interface DiffLine {
  op: "add" | "del" | "ctx";
  old_no?: number | null;
  new_no?: number | null;
  text: string;
  old_text?: string;
}

/** `DiffHunk` in `src/application/text_diff.rs`. */
interface DiffHunk {
  old_start: number;
  old_len: number;
  new_start: number;
  new_len: number;
  lines: DiffLine[];
}

/** The JSON diff of `GET /admin/producers/{name}/diff?format=json`. */
interface TextDiff {
  hunks: DiffHunk[];
}

/** `EndpointRef` in `src/application/move_service.rs`. */
interface EndpointRef {
  method: string;
  path: string;
}

/** `VersionEndpointChanges` in `src/application/move_service.rs` (san-1031). */
interface VersionEndpointChanges {
  api_type: string;
  version: string;
  stability: string;
  baseline: string | null;
  added: EndpointRef[];
  changed: EndpointRef[];
  removed: EndpointRef[];
  deprecated: EndpointRef[];
}

/** `EndpointMove` in `src/application/move_service.rs`. */
interface EndpointMove {
  method: string;
  path: string;
  change: "unchanged" | "compatible" | "replaced" | "changed" | "removed";
  deprecated: boolean;
  /** The replacement it moves to, for `replaced` (san-1053). */
  replaced_by?: EndpointRef;
}

/** `PinMoves` in `src/application/move_service.rs` (san-1031). */
interface PinMoves {
  producer: string;
  api_type: string;
  version: string;
  stability: string;
  newer: { version: string; stability: string; endpoints: EndpointMove[]; free: boolean }[];
  proposal: {
    version: string;
    stability: string;
    deprecated: EndpointRef[];
    replaced?: (EndpointRef & { replaced_by: EndpointRef })[];
  } | null;
}

/** `PinnedVersion` in `src/application/version_strip_service.rs` (san-1032). */
interface PinnedVersion {
  api_type: string;
  version: string;
  stability: string | null;
  consumers: string[];
}

/** `RequireSet` in `src/domain/models.rs` (san-1032). */
interface RequireSet {
  number: number;
  first_seen_at: string;
  pins: { producer: string; api_type: string; version: string }[];
}
