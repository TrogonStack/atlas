import path from "node:path";

export const SERVICE_PROTO = "trogonatlas/api/v1alpha1/service.proto";
export const DECISION_LOG_PROTO = "trogonatlas/api/adr/v1alpha1/decision_log.proto";
export const RUNTIME_PROTO_FILES = [
  "trogonatlas/annotation/v1alpha1/annotations.proto",
  "trogonatlas/adr/v1alpha1/record.proto",
  "trogonatlas/schema/v1alpha1/annotations.proto",
  "trogonatlas/architecture/v1alpha1/annotations.proto",
  "trogonatlas/eventmodel/v1alpha1/annotations.proto",
];

/**
 * service.proto lives three directories below the proto root:
 * `<root>/trogonatlas/api/v1alpha1/service.proto`.
 *
 * @param {string} servicePath
 * @returns {string}
 */
export function protoRootFromServicePath(servicePath) {
  return path.resolve(path.dirname(servicePath), "../../..");
}

/**
 * @param {string} serverDir Directory that contains this module's callers.
 * @returns {string}
 */
export function defaultServiceProtoPath(serverDir) {
  return path.resolve(serverDir, "../../../../proto", SERVICE_PROTO);
}

/**
 * @param {string} servicePath
 * @returns {{
 *   servicePath: string;
 *   protoRoot: string;
 *   includeDirs: string[];
 *   decisionLogPath: string;
 *   protobufJsFiles: string[];
 * }}
 */
export function resolveProtoLayout(servicePath) {
  const protoRoot = protoRootFromServicePath(servicePath);
  const decisionLogPath = path.resolve(protoRoot, DECISION_LOG_PROTO);
  return {
    servicePath,
    protoRoot,
    includeDirs: [protoRoot],
    decisionLogPath,
    protobufJsFiles: [
      servicePath,
      ...RUNTIME_PROTO_FILES.map((relative) => path.resolve(protoRoot, relative)),
      decisionLogPath,
    ],
  };
}
