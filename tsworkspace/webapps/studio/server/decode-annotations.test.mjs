import path from 'node:path';
import { fileURLToPath } from 'node:url';
import protobuf from 'protobufjs';
import { beforeAll, describe, expect, it } from 'vitest';
import { defaultServiceProtoPath, resolveProtoLayout } from './proto-paths.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const layout = resolveProtoLayout(defaultServiceProtoPath(here));
const SCHEMA = 'trogonatlas.schema.v1alpha1';
const ARCHITECTURE = 'trogonatlas.architecture.v1alpha1';
const EVENTMODEL = 'trogonatlas.eventmodel.v1alpha1';
const DECISION = 'trogonatlas.decision.v1alpha1';

let decodeAnnotations;
let root;

beforeAll(async () => {
  process.env.NODE_ENV = 'test';
  ({ decodeAnnotations } = await import('./index.mjs'));
  root = new protobuf.Root();
  root.resolvePath = (_origin, target) => path.resolve(layout.protoRoot, target);
  await root.load(layout.protobufJsFiles);
});

function encode(name, payload) {
  const type = root.lookupType(name);
  return Buffer.from(type.encode(type.fromObject(payload)).finish());
}

describe('decodeAnnotations', () => {
  it('decodes a scenario payload whose Struct descriptor is only used through Any', () => {
    const typeUrl = 'type.googleapis.com/google.protobuf.Struct';
    const value = encode('google.protobuf.Struct', {
      fields: {
        status: { stringValue: 'approved' },
        scores: { listValue: { values: [{ numberValue: 0 }, { nullValue: 0 }] } },
      },
    });
    const example = decodeAnnotations({ payload: { typeUrl, value } });
    expect(example.payload).toEqual({
      '@type': typeUrl,
      value: { status: 'approved', scores: [0, null] },
    });
  });

  it('preserves packed native metadata, optional presence, ordered identities and uint64 versions', () => {
    const generic = 'trogonatlas.annotation.v1alpha1';
    const payloads = [
      [`${ARCHITECTURE}.AgentAnnotation`, {
        model: { provider: { value: 'Example' }, version: { value: 'opaque-version' } },
        tools: [{ name: { value: 'lookup' }, type: { value: 'http' }, description: { value: 'Lookup' } }],
      }],
      [`${generic}.LifecycleAnnotation`, { status: 'draft', draft: { message: { value: 'Not ready' } } }],
      [`${generic}.BadgesAnnotation`, { badges: [{ content: { value: 'Preview' }, backgroundColor: { value: '#aAbBcC' }, textColor: { value: '#001122' } }] }],
      [`${generic}.ResourceGroupsAnnotation`, { groups: [{
        groupId: { value: '01900000-0000-7000-8000-000000000001' },
        sidebar: false,
        displayLimit: { value: 1 },
        items: ['01900000-0000-7000-8000-000000000002', '01900000-0000-7000-8000-000000000003'].map((value) => ({
          connectionId: { value },
          target: { kind: 'ENTITY_KIND_COMPONENT', id: { namespace: 'metadata', slug: 'target', version: '18446744073709551615' } },
        })),
      }] }],
    ];
    const component = root.lookupType(`${ARCHITECTURE}.Component`);
    const bytes = component.encode(component.fromObject({
      id: { namespace: 'metadata', slug: 'worker', version: '1' },
      title: 'Worker',
      metadata: payloads.map(([name, payload]) => ({ type_url: `type.googleapis.com/${name}`, value: encode(name, payload) })),
    })).finish();
    const wire = component.toObject(component.decode(bytes), { longs: String, enums: String });
    const decoded = decodeAnnotations({ component: wire }).component;
    expect(decoded.metadata.map((value) => value['@type'])).toEqual(payloads.map(([name]) => `type.googleapis.com/${name}`));
    expect(decoded.metadata[0].model).toEqual({ provider: { value: 'Example' }, version: { value: 'opaque-version' } });
    expect(decoded.metadata[0].tools[0].description).toEqual({ value: 'Lookup' });
    expect(decoded.metadata[1].draft).toEqual({ message: { value: 'Not ready' } });
    expect(decoded.metadata[2].badges[0].backgroundColor.value).toBe('#aAbBcC');
    const group = decoded.metadata[3].groups[0];
    expect(group.sidebar).toBe(false);
    expect(group.displayLimit.value).toBe(1);
    expect(group.items.map((item) => item.connectionId.value)).toEqual(['01900000-0000-7000-8000-000000000002', '01900000-0000-7000-8000-000000000003']);
    expect(group.items.map((item) => item.target.id.version)).toEqual(['18446744073709551615', '18446744073709551615']);
  });

  it('decodes a decision record profile with its source pin and enum name', () => {
    const name = 'trogonatlas.adr.v1alpha1.RecordAnnotation';
    const payload = {
      log: { value: 'platform' },
      recordId: { value: '0007' },
      sourceStatus: { value: 'Superseded by 0012' },
      template: 'RECORD_TEMPLATE_MADR',
      source: {
        document: { id: { namespace: 'adr', slug: 'platform-0007', version: '3' } },
        digest: { value: 'a'.repeat(64) },
      },
    };
    const [decoded] = decodeAnnotations([{ typeUrl: `type.googleapis.com/${name}`, value: encode(name, payload) }]);
    expect(decoded).toEqual({ '@type': `type.googleapis.com/${name}`, ...payload });
  });

  it('decodes record participants with enum names, assignees and the verdict date', () => {
    const name = 'trogonatlas.adr.v1alpha1.RecordAnnotation';
    const payload = {
      log: { value: 'platform' },
      recordId: { value: '0007' },
      participants: [
        { person: { id: { namespace: 'adr', slug: 'ada', version: '1' } }, role: 'PARTICIPANT_ROLE_AUTHOR' },
        {
          team: { id: { namespace: 'adr', slug: 'core', version: '2' } },
          role: 'PARTICIPANT_ROLE_REVIEWER',
          verdict: 'REVIEW_VERDICT_REJECTED',
          verdictOn: { value: '2026-02-03' },
        },
      ],
    };
    const [decoded] = decodeAnnotations([{ typeUrl: `type.googleapis.com/${name}`, value: encode(name, payload) }]);
    expect(decoded.participants).toEqual(payload.participants);
  });

  it.each([
    `${ARCHITECTURE}.AgentAnnotation`,
    'trogonatlas.annotation.v1alpha1.LifecycleAnnotation',
    'trogonatlas.annotation.v1alpha1.BadgesAnnotation',
    'trogonatlas.annotation.v1alpha1.ResourceGroupsAnnotation',
    'trogonatlas.adr.v1alpha1.RecordAnnotation',
  ])('keeps malformed known annotation %s visible as a decode failure', (name) => {
    const [decoded] = decodeAnnotations([{ typeUrl: `type.googleapis.com/${name}`, value: Buffer.from([0xff]) }]);
    expect(decoded).toMatchObject({ '@type': `type.googleapis.com/${name}`, '@decodeError': 'Malformed native annotation' });
    expect(decoded.value).toBeUndefined();
  });

  it('round-trips a UI failure mode through Entity metadata', () => {
    const name = `${EVENTMODEL}.FailureModeAnnotation`;
    const typeUrl = `type.googleapis.com/${name}`;
    const failure = {
      trigger: 'network disconnect',
      behavior: 'shows a banner and freezes the last good render',
      recovery: 'auto-reconnect with backoff',
    };
    const entity = root.lookupType('trogonatlas.model.v1alpha1.Entity');
    const record = entity.fromObject({
      ui: {
        id: { namespace: 'orders', slug: 'order-status', version: '1' },
        metadata: [{ type_url: typeUrl, value: encode(name, failure) }],
      },
    });
    const bytes = entity.encode(record).finish();
    const decoded = decodeAnnotations(entity.toObject(entity.decode(bytes), { longs: String }));
    expect(decoded.ui.metadata).toEqual([{ '@type': typeUrl, ...failure }]);
  });

  it('leaves failure mode bytes opaque under the schema package', () => {
    const typeUrl = `type.googleapis.com/${SCHEMA}.FailureModeAnnotation`;
    const value = encode(`${EVENTMODEL}.FailureModeAnnotation`, { trigger: 'timeout', behavior: 'show a retry link' });
    expect(decodeAnnotations([{ typeUrl, value }])).toEqual([{ typeUrl, value }]);
  });

  it('decodes Any annotations nested inside an Any-wrapped schema', () => {
    const annotation = encode(`${SCHEMA}.PersonalDataAnnotation`, { doc: 'customer email' });
    const schema = encode(`${SCHEMA}.Schema`, {
      title: 'Customer',
      fields: [
        {
          name: 'customer_id',
          metadata: [{ type_url: `type.googleapis.com/${SCHEMA}.PersonalDataAnnotation`, value: annotation }],
        },
      ],
    });

    const [decoded] = decodeAnnotations([
      { event: { schema: { typeUrl: `type.googleapis.com/${SCHEMA}.Schema`, value: schema } } },
    ]);

    expect(decoded.event.schema.fields[0].metadata[0]).toMatchObject({
      '@type': `type.googleapis.com/${SCHEMA}.PersonalDataAnnotation`,
      doc: 'customer email',
    });
  });

  it('decodes a DocumentCollectionAnnotation with the decision type URL', () => {
    const name = `${DECISION}.DocumentCollectionAnnotation`;
    const payload = { category: { value: 'Guides' }, description: { value: 'Retained collection' } };
    const typeUrl = `type.googleapis.com/${name}`;
    const [decoded] = decodeAnnotations([{ typeUrl, value: encode(name, payload) }]);
    expect(decoded).toMatchObject({
      '@type': typeUrl,
      category: { value: 'Guides' },
      description: { value: 'Retained collection' },
    });
  });

  it.each([
    `type.googleapis.com/${EVENTMODEL}.AgentAnnotation`,
    `type.googleapis.com/${EVENTMODEL}.Schema`,
    'type.googleapis.com/acme.v1.AgentAnnotation',
    `type.googleapis.com/not.${ARCHITECTURE}.AgentAnnotation`,
  ])('does not treat unknown or misleading type URL %s as a native annotation', (typeUrl) => {
    const [decoded] = decodeAnnotations([{ typeUrl, value: Buffer.from([0x0a, 0x01, 0x61]) }]);
    expect(decoded['@decodeError']).toBeUndefined();
    expect(decoded.model).toBeUndefined();
    expect(decoded.typeUrl ?? decoded['@type']).toBe(typeUrl);
  });
});
