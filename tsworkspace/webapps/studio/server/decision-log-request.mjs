import { isSafeNamespace } from "../shared/safe-namespace.mjs";
import { validateSourceRequest } from "./source-request.mjs";

/** Browser-facing query name to the `DecisionLogService` method it reads. */
export const DECISION_LOG_QUERIES = new Map([
  ["logs", "listDecisionLogs"],
  ["records", "listDecisionRecords"],
  ["record", "getDecisionRecord"],
]);

// Bounds the browser may ask for. The server enforces its own work budget;
// these keep a crafted link from asking the gateway to relay an unbounded
// request.
export const MAX_NAMESPACES = 50;
export const MAX_PAGE_SIZE = 200;
const MAX_LOG_BYTES = 256;
const MAX_RECORD_ID_BYTES = 128;
const MAX_PAGE_TOKEN_BYTES = 4096;
const CALENDAR_DATE = /^[0-9]{4}-[0-9]{2}-[0-9]{2}$/;

/** @param {string} message */
function reject(message) {
  throw Object.assign(new TypeError(message), { status: 400 });
}

/** @param {unknown} value */
function hasControlCharacter(value) {
  for (const ch of /** @type {string} */ (value)) {
    const code = /** @type {number} */ (ch.codePointAt(0));
    if (code <= 0x1f || (code >= 0x7f && code <= 0x9f)) return true;
  }
  return false;
}

/**
 * Mirrors the record profile admission rule for a log name: nonblank, at most
 * 256 bytes, no `/` or `\`. Control characters are refused here too, so a
 * crafted name never reaches a log line or gRPC metadata.
 * @param {unknown} message
 * @param {string} at
 */
function checkLog(message, at) {
  const value = /** @type {{ value?: unknown } | undefined} */ (message)?.value;
  if (typeof value !== "string" || value.trim() === "") return reject(`${at}: expected a nonblank log name`);
  if (Buffer.byteLength(value) > MAX_LOG_BYTES) return reject(`${at}: log name is longer than ${MAX_LOG_BYTES} bytes`);
  if (/[/\\]/.test(value) || hasControlCharacter(value)) return reject(`${at}: log name has a forbidden character`);
}

/**
 * Mirrors the record profile admission rule for a record id: nonblank, at most
 * 128 bytes, no control characters.
 * @param {unknown} message
 * @param {string} at
 */
function checkRecordId(message, at) {
  const value = /** @type {{ value?: unknown } | undefined} */ (message)?.value;
  if (typeof value !== "string" || value.trim() === "") return reject(`${at}: expected a nonblank record id`);
  if (Buffer.byteLength(value) > MAX_RECORD_ID_BYTES) return reject(`${at}: record id is longer than ${MAX_RECORD_ID_BYTES} bytes`);
  if (hasControlCharacter(value)) return reject(`${at}: record id has a control character`);
}

/** @param {unknown} message @param {string} at */
function checkDate(message, at) {
  const value = /** @type {{ value?: unknown } | undefined} */ (message)?.value;
  if (typeof value !== "string" || !CALENDAR_DATE.test(value)) return reject(`${at}: expected a YYYY-MM-DD date`);
}

/**
 * Validates one decision log request before it reaches the serializer, which
 * would otherwise coerce a wrong-typed value into a different request.
 * @param {string} method
 * @param {import("protobufjs").Type} type
 * @param {unknown} input
 */
export function validateDecisionLogRequest(method, type, input) {
  try {
    validateSourceRequest(type, input);
  } catch {
    return reject("invalid decision log request");
  }
  const request = /** @type {Record<string, any>} */ (input);
  if (method === "listDecisionLogs") {
    const namespaces = request.namespaces ?? [];
    if (namespaces.length > MAX_NAMESPACES) return reject(`namespaces: at most ${MAX_NAMESPACES} are allowed`);
    for (const namespace of namespaces) {
      if (!isSafeNamespace(namespace)) return reject("namespaces: invalid namespace");
    }
    return;
  }
  if (!isSafeNamespace(request.namespace)) return reject("namespace: invalid namespace");
  checkLog(request.log, "log");
  if (method === "getDecisionRecord") {
    checkRecordId(request.recordId, "recordId");
    return;
  }
  if (request.decidedFrom !== undefined) checkDate(request.decidedFrom, "decidedFrom");
  if (request.decidedTo !== undefined) checkDate(request.decidedTo, "decidedTo");
  if (request.pageSize !== undefined && (request.pageSize < 1 || request.pageSize > MAX_PAGE_SIZE)) {
    return reject(`pageSize: expected 1 to ${MAX_PAGE_SIZE}`);
  }
  if (request.pageToken !== undefined && Buffer.byteLength(request.pageToken) > MAX_PAGE_TOKEN_BYTES) {
    return reject("pageToken: too long");
  }
}
