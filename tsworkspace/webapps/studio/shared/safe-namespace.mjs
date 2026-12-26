/**
 * Mirrors `trogon_atlas_core::validate_id_component`: ASCII alphanumerics plus
 * `-_.`, no leading dot, not "." or "..", 1-200 chars.
 *
 * URL-derived namespace tokens are user-controllable. This predicate keeps a
 * crafted link from smuggling a hostile token into list calls or titles.
 *
 * @param {unknown} value
 * @returns {boolean}
 */
export function isSafeNamespace(value) {
  if (typeof value !== 'string') return false;
  if (value.length === 0 || value.length > 200) return false;
  if (value === '.' || value === '..') return false;
  if (value.startsWith('.')) return false;
  for (const ch of value) {
    const safe =
      (ch >= 'a' && ch <= 'z') ||
      (ch >= 'A' && ch <= 'Z') ||
      (ch >= '0' && ch <= '9') ||
      ch === '-' ||
      ch === '_' ||
      ch === '.';
    if (!safe) return false;
  }
  return true;
}

/**
 * Longest name `isSafeBranchName` accepts: `@owner:first/second`, each part up
 * to 200 chars.
 */
export const BRANCH_NAME_MAX_LENGTH = 603;

/**
 * Mirrors the server's branch-name rule (`validate_branch_name` in
 * `trogon-atlas-server/src/conv.rs`): a classic name such as
 * "alex/retention-rework", or an owned one written `@owner:name`, whose name
 * half is a classic name.
 *
 * @param {unknown} value
 * @returns {boolean}
 */
export function isSafeBranchName(value) {
  if (typeof value !== 'string') return false;
  const split = value.startsWith('@') ? value.indexOf(':') : -1;
  if (split === -1) return isSafeClassicBranchName(value);
  return isSafeNamespace(value.slice(1, split)) && isSafeClassicBranchName(value.slice(split + 1));
}

/**
 * At most one '/' separator, each segment validated by the same
 * `isSafeNamespace` charset, and the reserved name "meta" (case-insensitive)
 * rejected outright since the store uses it internally.
 *
 * @param {string} value
 * @returns {boolean}
 */
function isSafeClassicBranchName(value) {
  if (value.toLowerCase() === 'meta') return false;
  const segments = value.split('/');
  if (segments.length > 2) return false;
  return segments.every(isSafeNamespace);
}

/**
 * Changeset ids are UUIDv7 in the canonical lowercase form the server mints,
 * so anything else cannot name a changeset and is refused before any call.
 *
 * @param {unknown} value
 * @returns {boolean}
 */
export function isChangesetId(value) {
  return typeof value === 'string' && /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/.test(value);
}
