import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import grpc from "@grpc/grpc-js";
import protoLoader from "@grpc/proto-loader";
import protobuf from "protobufjs";
import { afterAll, beforeAll, describe, expect, it } from "vitest";
import {
  SERVICE_PROTO,
  defaultServiceProtoPath,
  protoRootFromServicePath,
  resolveProtoLayout,
} from "./proto-paths.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const defaultPath = defaultServiceProtoPath(here);
const overrideRoot = fs.mkdtempSync(path.join(os.tmpdir(), "studio-proto-override-"));
const overridePath = path.join(overrideRoot, SERVICE_PROTO);

beforeAll(() => {
  fs.cpSync(path.resolve(here, "../../../../proto"), overrideRoot, { recursive: true });
});

afterAll(() => {
  fs.rmSync(overrideRoot, { recursive: true, force: true });
});

function loadGrpc(servicePath) {
  const layout = resolveProtoLayout(servicePath);
  const definition = protoLoader.loadSync([layout.servicePath, layout.decisionLogPath], {
    keepCase: false,
    longs: String,
    enums: String,
    defaults: false,
    oneofs: false,
    includeDirs: layout.includeDirs,
  });
  return grpc.loadPackageDefinition(definition);
}

async function loadProtobufjs(servicePath) {
  const layout = resolveProtoLayout(servicePath);
  const root = new protobuf.Root();
  root.resolvePath = (_origin, target) => path.resolve(layout.protoRoot, target);
  return root.load(layout.protobufJsFiles);
}

describe.each([
  ["default PROTO_PATH", defaultPath],
  ["overridden PROTO_PATH", overridePath],
])("canonical descriptors from %s", (_label, servicePath) => {
  it("resolves api/adr/v1alpha1/decision_log.proto from the same proto root", () => {
    const layout = resolveProtoLayout(servicePath);
    expect(layout.protoRoot).toBe(protoRootFromServicePath(servicePath));
    expect(layout.decisionLogPath).toBe(
      path.join(layout.protoRoot, "trogonatlas/api/adr/v1alpha1/decision_log.proto"),
    );
  });

  it("loads AtlasService and DecisionLogService through grpc-js", () => {
    const loaded = /** @type {any} */ (loadGrpc(servicePath));
    expect(typeof loaded.trogonatlas.api.v1alpha1.AtlasService).toBe("function");
    expect(loaded.trogonatlas.api.eventmodel).toBeUndefined();
    expect(typeof loaded.trogonatlas.api.adr.v1alpha1.DecisionLogService).toBe("function");
    const atlasMethods = Object.values(loaded.trogonatlas.api.v1alpha1.AtlasService.service).map(
      (method) => method.path,
    );
    expect(atlasMethods.some((method) => method.endsWith("/GetServerInfo"))).toBe(true);
    expect(
      atlasMethods.every((method) => method.startsWith("/trogonatlas.api.v1alpha1.AtlasService/")),
    ).toBe(true);
    const logMethods = Object.values(loaded.trogonatlas.api.adr.v1alpha1.DecisionLogService.service).map(
      (method) => method.path,
    );
    expect(logMethods.toSorted()).toEqual([
      "/trogonatlas.api.adr.v1alpha1.DecisionLogService/GetDecisionRecord",
      "/trogonatlas.api.adr.v1alpha1.DecisionLogService/ListDecisionLogs",
      "/trogonatlas.api.adr.v1alpha1.DecisionLogService/ListDecisionRecords",
      "/trogonatlas.api.adr.v1alpha1.DecisionLogService/ListDecisionRevisions",
    ]);
  });

  it("loads moved and Any-only types through protobufjs", async () => {
    const root = await loadProtobufjs(servicePath);
    const present = [
      "trogonatlas.model.v1alpha1.Entity",
      "trogonatlas.catalog.v1alpha1.Artifact",
      "trogonatlas.catalog.v1alpha1.CatalogCheckedScope",
      "trogonatlas.graph.v1alpha1.Reference",
      "trogonatlas.analysis.v1alpha1.InferredFieldMapping",
      "trogonatlas.attestation.v1alpha1.AttestedModelBundle",
      "trogonatlas.validation.v1alpha1.ValidationIssue",
      "trogonatlas.source.v1alpha1.SourceCommitMarker",
      "trogonatlas.schema.v1alpha1.Schema",
      "trogonatlas.schema.v1alpha1.DerivedFieldAnnotation",
      "trogonatlas.schema.v1alpha1.PersonalDataAnnotation",
      "trogonatlas.schema.v1alpha1.DomainTagAnnotation",
      "trogonatlas.architecture.v1alpha1.AgentAnnotation",
      "trogonatlas.decision.v1alpha1.DocumentCollectionAnnotation",
      "trogonatlas.eventmodel.v1alpha1.FailureModeAnnotation",
      "trogonatlas.eventmodel.v1alpha1.OrphanAnnotation",
      "trogonatlas.eventmodel.v1alpha1.Event",
      "trogonatlas.api.v1alpha1.GetServerInfoRequest",
      "trogonatlas.api.adr.v1alpha1.GetDecisionRecordRequest",
    ];
    for (const name of present) {
      expect(root.lookupType(name).fullName).toBe(`.${name}`);
    }
    expect(root.lookupEnum("trogonatlas.identity.v1alpha1.EntityKind").fullName)
      .toBe(".trogonatlas.identity.v1alpha1.EntityKind");
    const absent = [
      "trogonatlas.api.v1alpha1.Artifact",
      "trogonatlas.api.v1alpha1.CatalogCheckedScope",
      "trogonatlas.api.v1alpha1.Reference",
      "trogonatlas.api.v1alpha1.InferredFieldMapping",
      "trogonatlas.api.v1alpha1.AttestedModelBundle",
      "trogonatlas.api.v1alpha1.ValidationIssue",
      "trogonatlas.api.v1alpha1.SourceCommitMarker",
      "trogonatlas.eventmodel.v1alpha1.Entity",
      "trogonatlas.eventmodel.v1alpha1.Schema",
      "trogonatlas.eventmodel.v1alpha1.AgentAnnotation",
      "trogonatlas.schema.v1alpha1.FailureModeAnnotation",
      "trogonatlas.eventmodel.v1alpha1.DocumentCollectionAnnotation",
      "trogonatlas.api.eventmodel.v1alpha1.GetServerInfoRequest",
    ];
    for (const name of absent) {
      expect(() => root.lookupType(name)).toThrow(new RegExp(name.replaceAll(".", "\\.")));
    }
    expect(() => root.lookupEnum("trogonatlas.eventmodel.v1alpha1.EntityKind"))
      .toThrow(/trogonatlas\.eventmodel\.v1alpha1\.EntityKind/);
  });

  it("round-trips a Schema Any and an AgentAnnotation through the real codecs", async () => {
    const root = await loadProtobufjs(servicePath);
    const schema = root.lookupType("trogonatlas.schema.v1alpha1.Schema");
    const encoded = schema.encode(schema.fromObject({ title: "Order", fields: [{ name: "id" }] })).finish();
    const any = root.lookupType("google.protobuf.Any");
    const typeUrl = "type.googleapis.com/trogonatlas.schema.v1alpha1.Schema";
    const wrapped = any.decode(any.encode({ type_url: typeUrl, value: encoded }).finish());
    expect(wrapped.type_url).toBe(typeUrl);
    const payload = root.lookupType(wrapped.type_url.split("/").pop());
    expect(payload.toObject(payload.decode(wrapped.value))).toMatchObject({ title: "Order" });
    const agent = root.lookupType("trogonatlas.architecture.v1alpha1.AgentAnnotation");
    const agentBytes = agent.encode(agent.fromObject({
      model: { provider: { value: "Example" } },
    })).finish();
    expect(agent.toObject(agent.decode(agentBytes), { longs: String, enums: String }).model.provider.value)
      .toBe("Example");
  });
});

describe("bridge registry constructors", () => {
  it("constructs both gRPC services from the real package definition", () => {
    const loaded = /** @type {any} */ (loadGrpc(defaultPath));
    const atlas = new loaded.trogonatlas.api.v1alpha1.AtlasService(
      "127.0.0.1:1",
      grpc.credentials.createInsecure(),
    );
    const logs = new loaded.trogonatlas.api.adr.v1alpha1.DecisionLogService(
      "127.0.0.1:1",
      grpc.credentials.createInsecure(),
    );
    expect(typeof atlas.getServerInfo).toBe("function");
    expect(typeof logs.listDecisionLogs).toBe("function");
    atlas.close();
    logs.close();
  });
});
