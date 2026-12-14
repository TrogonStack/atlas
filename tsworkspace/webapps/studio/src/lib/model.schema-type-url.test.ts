import { describe, expect, it } from 'vitest';
import type { WireEntityEnvelope } from './api';
import { buildModel } from './model';

const SCHEMA = 'trogonatlas.schema.v1alpha1.Schema';

function eventWithSchema(schema: Record<string, unknown>): WireEntityEnvelope {
  return {
    event: {
      id: { namespace: 'orders', slug: 'placed', version: '1' },
      title: 'Order placed',
      schema,
    },
  };
}

describe('schema Any type URLs', () => {
  it.each([SCHEMA, `type.googleapis.com/${SCHEMA}`, `https://example.test/types/${SCHEMA}`])(
    'reads FieldSpec from known schema type URL %s',
    (typeUrl) => {
      const model = buildModel([
        eventWithSchema({
          '@type': typeUrl,
          title: 'OrderPlaced',
          fields: [{ name: 'orderId' }, { name: 'total' }],
        }),
      ]);
      expect(model.entities.find((entity) => entity.kind === 'event')?.fields.map((field) => field.name)).toEqual([
        'orderId',
        'total',
      ]);
    },
  );

  it.each([
    'trogonatlas.eventmodel.v1alpha1.Schema',
    'type.googleapis.com/trogonatlas.eventmodel.v1alpha1.Schema',
    'type.googleapis.com/acme.v1.Schema',
    'type.googleapis.com/not.trogonatlas.schema.v1alpha1.Schema',
  ])('does not treat misleading or retired type URL %s as the built-in Schema', (typeUrl) => {
    const model = buildModel([
      eventWithSchema({
        '@type': typeUrl,
        title: 'TenantSchema',
        fields: [{ name: 'shouldNotSurface' }],
      }),
    ]);
    expect(model.entities.find((entity) => entity.kind === 'event')?.fields).toEqual([]);
  });
});
