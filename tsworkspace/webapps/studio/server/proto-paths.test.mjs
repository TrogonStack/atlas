import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import {
  DECISION_LOG_PROTO,
  SERVICE_PROTO,
  defaultServiceProtoPath,
  protoRootFromServicePath,
  resolveProtoLayout,
} from "./proto-paths.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));

describe("Studio proto root resolution", () => {
  it("defaults service.proto to the Atlas API path three directories below the proto root", () => {
    const servicePath = defaultServiceProtoPath(here);
    expect(servicePath.endsWith(path.join("proto", SERVICE_PROTO))).toBe(true);
    expect(protoRootFromServicePath(servicePath)).toBe(path.resolve(here, "../../../../proto"));
  });

  it("derives the include root and decision-log proto from an overridden PROTO_PATH", () => {
    const overrideRoot = fs.mkdtempSync(path.join(os.tmpdir(), "studio-proto-override-"));
    try {
      const servicePath = path.join(overrideRoot, SERVICE_PROTO);
      const layout = resolveProtoLayout(servicePath);
      expect(layout.protoRoot).toBe(overrideRoot);
      expect(layout.includeDirs).toEqual([overrideRoot]);
      expect(layout.decisionLogPath).toBe(path.join(overrideRoot, DECISION_LOG_PROTO));
      expect(layout.protobufJsFiles).toContain(servicePath);
      expect(layout.protobufJsFiles).toContain(layout.decisionLogPath);
      expect(layout.protobufJsFiles).toContain(
        path.join(overrideRoot, "trogonatlas/schema/v1alpha1/annotations.proto"),
      );
      expect(layout.protobufJsFiles).toContain(
        path.join(overrideRoot, "trogonatlas/architecture/v1alpha1/annotations.proto"),
      );
      expect(layout.protobufJsFiles).toContain(
        path.join(overrideRoot, "trogonatlas/eventmodel/v1alpha1/annotations.proto"),
      );
    } finally {
      fs.rmSync(overrideRoot, { recursive: true, force: true });
    }
  });

  it("keeps deployed /app/proto layouts three directories above service.proto", () => {
    const servicePath = "/app/proto/trogonatlas/api/v1alpha1/service.proto";
    expect(protoRootFromServicePath(servicePath)).toBe("/app/proto");
    expect(resolveProtoLayout(servicePath).decisionLogPath).toBe(
      "/app/proto/trogonatlas/api/adr/v1alpha1/decision_log.proto",
    );
  });
});
