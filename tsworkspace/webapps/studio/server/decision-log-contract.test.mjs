import path from 'node:path';
import protobuf from 'protobufjs';
import protoLoader from '@grpc/proto-loader';
import { describe, expect, it } from 'vitest';
import { DECISION_LOG_QUERIES, validateDecisionLogRequest } from './decision-log-request.mjs';

const protoRoot = path.resolve(import.meta.dirname, '../../../../proto');
const servicePath = path.join(protoRoot, 'trogonatlas/api/adr/v1alpha1/decision_log.proto');
const root = new protobuf.Root();
root.resolvePath = (_origin, target) => path.resolve(protoRoot, target);
root.loadSync(servicePath);
const definitions = protoLoader.loadSync(servicePath, {
  keepCase: false,
  longs: String,
  enums: String,
  defaults: false,
  oneofs: false,
  includeDirs: [protoRoot],
});
const service = definitions['trogonatlas.api.adr.v1alpha1.DecisionLogService'];
const log = { value: 'platform' };

function type(rpc) {
  return root.lookupType(`trogonatlas.api.adr.v1alpha1.${rpc}Request`);
}
function roundTrip(rpc, input) {
  validateDecisionLogRequest(rpc[0].toLowerCase() + rpc.slice(1), type(rpc), input);
  const method = Object.values(service).find((item) => item.path.endsWith(`/${rpc}`));
  const codec = definitions[`trogonatlas.api.adr.v1alpha1.${rpc}Request`];
  return codec.deserialize(method.requestSerialize(input));
}

describe('decision log proto contract', () => {
  it('loads the service with its read methods', () => {
    const names = Object.values(service).map((item) => item.path);
    expect(names.toSorted()).toEqual([
      '/trogonatlas.api.adr.v1alpha1.DecisionLogService/GetDecisionRecord',
      '/trogonatlas.api.adr.v1alpha1.DecisionLogService/ListDecisionLogs',
      '/trogonatlas.api.adr.v1alpha1.DecisionLogService/ListDecisionRecords',
      '/trogonatlas.api.adr.v1alpha1.DecisionLogService/ListDecisionRevisions',
    ]);
  });

  it('maps every browser query name to a method the service has', () => {
    for (const method of DECISION_LOG_QUERIES.values()) {
      const rpc = method[0].toUpperCase() + method.slice(1);
      expect(Object.values(service).some((item) => item.path.endsWith(`/${rpc}`))).toBe(true);
      expect(type(rpc)).toBeTruthy();
    }
    expect(DECISION_LOG_QUERIES.size).toBe(3);
  });

  it('exposes only read request shapes: no mutation field or method is reachable', () => {
    expect(Object.keys(service).every((name) => /^(list|get)/i.test(name))).toBe(true);
  });

  it('preserves every request field through the actual serializer', () => {
    expect(roundTrip('ListDecisionLogs', { namespaces: ['a', 'b'] })).toEqual({ namespaces: ['a', 'b'] });
    const records = {
      namespace: 'platform',
      log,
      status: 'DECISION_STATUS_SUPERSEDED',
      decidedFrom: { value: '2026-01-01' },
      decidedTo: { value: '2026-02-01' },
      sourceState: 'SOURCE_STATE_UNAVAILABLE',
      pageSize: 25,
      pageToken: 'opaque',
    };
    expect(roundTrip('ListDecisionRecords', records)).toEqual(records);
    const record = { namespace: 'platform', log, recordId: { value: '0007' } };
    expect(roundTrip('GetDecisionRecord', record)).toEqual(record);
  });

  it('decodes responses with string enums and absent unset fields', () => {
    const method = Object.values(service).find((item) => item.path.endsWith('/ListDecisionRecords'));
    const response = {
      records: [
        {
          profile: { log, recordId: { value: '0001' } },
          status: 'DECISION_STATUS_ACCEPTED',
          sourceState: 'SOURCE_STATE_STALE',
        },
      ],
      nextPageToken: 'next',
    };
    expect(method.responseDeserialize(method.responseSerialize(response))).toEqual(response);
  });

  it('refuses an enum typo before the serializer can coerce it', () => {
    expect(() => roundTrip('ListDecisionRecords', { namespace: 'platform', log, status: 'TYPO' })).toThrow(/invalid/);
  });
});
