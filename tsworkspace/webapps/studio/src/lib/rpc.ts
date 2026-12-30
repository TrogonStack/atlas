import {
  createRegistry,
  fromJson,
  isMessage,
  toJson,
  type DescField,
  type DescMethod,
  type JsonValue,
  type Message,
  type MessageShape,
} from '@bufbuild/protobuf';
import {
  isReflectList,
  isReflectMap,
  isReflectMessage,
  reflect,
  type ReflectMessage,
} from '@bufbuild/protobuf/reflect';
import { anyUnpack, AnySchema, StructSchema } from '@bufbuild/protobuf/wkt';
import { createClient } from '@connectrpc/connect';
import { createGrpcWebTransport } from '@connectrpc/connect-web';
import { RecordAnnotationSchema } from '../gen/trogonatlas/adr/v1alpha1/record_pb';
import {
  BadgesAnnotationSchema,
  LifecycleAnnotationSchema,
  ResourceGroupsAnnotationSchema,
} from '../gen/trogonatlas/annotation/v1alpha1/annotations_pb';
import { DecisionLogService } from '../gen/trogonatlas/api/adr/v1alpha1/decision_log_pb';
import { ExploreVocabulariesResponseSchema } from '../gen/trogonatlas/api/v1alpha1/ontology_explorer_pb';
import { AtlasService } from '../gen/trogonatlas/api/v1alpha1/service_pb';
import { AgentAnnotationSchema } from '../gen/trogonatlas/architecture/v1alpha1/annotations_pb';
import { RetainedContentSchema } from '../gen/trogonatlas/decision/v1alpha1/decision_document_pb';

export { AtlasService, DecisionLogService };
const transport = createGrpcWebTransport({ baseUrl: '/api/rpc' });
export const atlasClient = createClient(AtlasService, transport);
export const decisionClient = createClient(DecisionLogService, transport);

// Annotation types are carried inside Any, so the services need not import them.
const nativeAnnotations = new Set<string>([
  AgentAnnotationSchema.typeName,
  LifecycleAnnotationSchema.typeName,
  BadgesAnnotationSchema.typeName,
  ResourceGroupsAnnotationSchema.typeName,
  RecordAnnotationSchema.typeName,
]);
const files = new Set([
  AtlasService.file,
  DecisionLogService.file,
  AgentAnnotationSchema.file,
  BadgesAnnotationSchema.file,
]);
for (const file of files) {
  for (const dependency of file.dependencies) files.add(dependency);
}
const registry = createRegistry(...files, StructSchema);

export function rpcInput<M extends DescMethod>(method: M, json: unknown): MessageShape<M['input']> {
  return fromJson<M['input']>(method.input, json as JsonValue, { registry });
}

// Saved boards and live reads share a view model. Preserve its byte arrays,
// structured durations and opaque annotations independently of the transport.
export function studioView(message: Message): Record<string, unknown> {
  const schema = registry.getMessage(message.$typeName);
  if (!schema) throw new Error('Unknown Studio response type');
  if (isMessage(message, ExploreVocabulariesResponseSchema)) {
    return toJson(ExploreVocabulariesResponseSchema, message, { alwaysEmitImplicit: true }) as Record<string, unknown>;
  }
  return view(reflect(schema, message), 0);
}

function view(source: ReflectMessage, depth: number): Record<string, unknown> {
  const { message } = source;
  if (isMessage(message, RetainedContentSchema)) {
    return toJson(RetainedContentSchema, message) as Record<string, unknown>;
  }
  if (isMessage(message, AnySchema) && depth < 20 && message.typeUrl.startsWith('type.googleapis.com/')) {
    const name = message.typeUrl.slice('type.googleapis.com/'.length);
    const schema = registry.getMessage(name);
    if (schema) {
      try {
        const payload = anyUnpack(message, schema);
        if (payload && isMessage(payload, StructSchema)) {
          return { '@type': message.typeUrl, value: toJson(StructSchema, payload) };
        }
        if (payload) return { '@type': message.typeUrl, ...view(reflect(schema, payload), depth + 1) };
      } catch {
        if (nativeAnnotations.has(name)) {
          return { '@type': message.typeUrl, '@decodeError': 'Malformed native annotation' };
        }
        // Keep unrecognized payloads readable as their original type URL and bytes.
      }
    }
  }
  const result: Record<string, unknown> = {};
  for (const field of source.fields) {
    if (source.isSet(field)) result[field.jsonName] = fieldView(field, source.get(field), depth);
  }
  return result;
}

function fieldView(field: DescField, value: unknown, depth: number): unknown {
  if (isReflectMessage(value)) return view(value, depth);
  if (isReflectList(value)) return Array.from(value, (item) => fieldView(field, item, depth));
  if (isReflectMap(value)) return Object.fromEntries(Array.from(value, ([k, v]) => [k, fieldView(field, v, depth)]));
  if (value instanceof Uint8Array) return { type: 'Buffer', data: Array.from(value) };
  if (typeof value === 'bigint') return String(value);
  if (field.enum && typeof value === 'number') return field.enum.value[value]?.name ?? value;
  return value;
}
