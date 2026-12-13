import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, expect, it, vi } from 'vitest';
import { buildModel, fieldTypeLabel, wireKind } from '@/lib/model';
import { EnumerationDetails } from './EnumerationDetails';

const id = (slug: string, version = '1') => ({ namespace: 'shop', slug, version });

function fixture() {
  return buildModel([
    {
      enumeration: {
        id: id('order-status'),
        title: 'Order status',
        values: ['open', 'closed'],
      },
    },
    {
      event: {
        id: id('placed'),
        title: 'Order placed',
        schema: {
          '@type': 'type.googleapis.com/trogonatlas.eventmodel.v1alpha1.Schema',
          fields: [
            {
              name: 'status',
              type: { enumeration: { ref: { id: id('order-status') } } },
            },
            {
              name: 'channel',
              type: { enumeration: { values: ['web', 'store'] } },
            },
          ],
        },
      },
    },
  ]);
}

afterEach(cleanup);

it('maps the wire kind to the Studio kind', () => {
  expect(wireKind('ENTITY_KIND_ENUMERATION')).toBe('enumeration');
  expect(fixture().byKind.get('enumeration')).toHaveLength(1);
});

it('labels named and inline enum fields', () => {
  const event = fixture().entities.find((entity) => entity.kind === 'event');
  expect(event?.fields.map(fieldTypeLabel)).toEqual(['enum shop/order-status@1', 'enum(web | store)']);
});

it('shows a named enum ref nested inside an object field', () => {
  const model = buildModel([
    {
      enumeration: {
        id: id('order-status'),
        title: 'Order status',
        values: ['open', 'closed'],
      },
    },
    {
      schema: {
        id: id('order'),
        title: 'Order',
        fields: [
          {
            name: 'details',
            type: {
              object: {
                fields: [
                  {
                    name: 'status',
                    type: { enumeration: { ref: { id: id('order-status') } } },
                  },
                ],
              },
            },
          },
        ],
      },
    },
  ]);
  const schema = model.entities.find((entity) => entity.kind === 'schema');
  const enumeration = model.entities.find((entity) => entity.kind === 'enumeration');
  if (!schema || !enumeration) throw new Error('fixture missing');
  const select = vi.fn();
  render(<EnumerationDetails entity={schema} model={model} onSelect={select} />);
  fireEvent.click(screen.getByRole('button', { name: /details\.status: shop\/order-status@1/ }));
  expect(select).toHaveBeenCalledWith(enumeration.key);
});

it('shows Enumeration values and links a named enum ref', () => {
  const model = fixture();
  const enumeration = model.entities.find((entity) => entity.kind === 'enumeration');
  const event = model.entities.find((entity) => entity.kind === 'event');
  if (!enumeration || !event) throw new Error('fixture missing');
  const select = vi.fn();
  render(<EnumerationDetails entity={enumeration} model={model} onSelect={select} />);
  expect(screen.getByText('open')).toBeDefined();
  expect(screen.getByText('closed')).toBeDefined();
  cleanup();
  render(<EnumerationDetails entity={event} model={model} onSelect={select} />);
  fireEvent.click(screen.getByRole('button', { name: /status: shop\/order-status@1/ }));
  expect(select).toHaveBeenCalledWith(enumeration.key);
});
