import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { withNuqsTestingAdapter } from 'nuqs/adapters/testing';
import { afterEach, beforeAll, expect, it, vi } from 'vitest';
import * as api from '@/lib/api';
import * as download from '@/lib/download';
import { buildModel, type EntityKind } from '@/lib/model';
import { installSnapshot } from '@/lib/snapshot';
import { selectOption } from '@/test/selectOption';
import { RecordAnnotationDetails } from './AgentMetadataDetails';
import { SliceBoard } from './canvas/SliceBoard';
import { Inspector } from './Inspector';
import { DataProductInspector } from './DataProductInspector';
import { DecisionDocumentInspector } from './DecisionDocumentInspector';
import { DesignGraphInspector } from './DesignGraphInspector';
import { TypeLibrarySources } from './TypeLibraryPanels';
import { UiHostingDetails } from './UiHostingDetails';

const id = (slug: string) => ({ namespace: 'shop', slug, version: '1' });
const subject = (slug: string) => ({ subject: { entity: { kind: 'ENTITY_KIND_COMPONENT', id: id(slug) } } });
function entity(kind: EntityKind, fields: Record<string, unknown>) {
  return buildModel([{ [kind]: { id: id(kind), ...fields }, system: { uid: 'captured-owner' } }]).entities[0];
}

beforeAll(() => {
  installSnapshot({ version: 1, capturedAt: '2026-12-30T00:00:00Z', namespace: 'shop', slug: 'order', responses: {} });
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

it('shows captured documents and local anchors without requesting catalog details or amendments', async () => {
  const lookups = [
    vi.spyOn(api, 'getDocumentDetail'),
    vi.spyOn(api, 'getDecisionDetail'),
    vi.spyOn(api, 'listDecisionAmendments'),
    vi.spyOn(api, 'listIncomingDecisionDeclarations'),
    vi.spyOn(api, 'listIncomingDocumentDeclarations'),
    vi.spyOn(api, 'listSubjectDecisions'),
    vi.spyOn(api, 'listSubjectDocuments'),
  ];
  const document = entity('document', {
    retained: { content: 'Shipping terms', digest: { sha256: 'a'.repeat(64) } },
    subjects: [subject('shipping')],
    anchors: [{ anchorId: { value: 'domestic' } }],
  });
  const { rerender } = render(<DecisionDocumentInspector entity={document} />);
  expect(screen.getByText('Shipping terms')).toBeTruthy();
  expect(screen.queryByRole('combobox', { name: 'Exact catalog subject' })).toBeNull();
  await selectOption('Exact document selection', 'Pinned anchor · domestic');
  expect(screen.getByText(/"expectedDigest"/)).toBeTruthy();
  rerender(<DecisionDocumentInspector entity={entity('decision', { subjects: [subject('billing')] })} />);
  expect(screen.getByText(/"billing"/)).toBeTruthy();
  expect(screen.queryByText(/Checking backend|Checking amendments/)).toBeNull();
  for (const lookup of lookups) expect(lookup).not.toHaveBeenCalled();
});

it('presents captured document bytes inertly and preserves the local download', () => {
  const save = vi.spyOn(download, 'downloadBytes').mockReturnValue(vi.fn());
  const content = '<em>Shipping terms</em>';
  const document = entity('document', {
    filename: { value: 'terms.txt' },
    retainedContent: { mediaType: { value: 'text/plain' }, digest: { sha256: 'b'.repeat(64) }, content: btoa(content) },
  });
  render(<DecisionDocumentInspector entity={document} />);
  expect(screen.getByText(content).tagName).toBe('PRE');
  expect(screen.queryByRole('combobox')).toBeNull();
  fireEvent.click(screen.getByRole('button', { name: 'Download exact bytes (terms.txt)' }));
  const [filename, bytes] = save.mock.calls[0];
  expect(filename).toBe('terms.txt');
  expect([...bytes]).toEqual([...new TextEncoder().encode(content)]);
});

it('selects authored design subjects without loading topology or incoming references', async () => {
  const lookups = [
    vi.spyOn(api, 'getDesignGraphDetail'),
    vi.spyOn(api, 'traverseDesignGraphTopology'),
    vi.spyOn(api, 'listIncomingDesignGraphSubflows'),
    vi.spyOn(api, 'listSubjectDesignGraphs'),
  ];
  const graph = entity('designGraph', { subjects: [subject('billing'), subject('shipping')] });
  render(<DesignGraphInspector entity={graph} />);
  await selectOption('Exact catalog subject', 'Authored exact subject 2');
  expect(screen.getAllByText(/"shipping"/)).toHaveLength(2);
  expect(screen.queryByText(/backend/i)).toBeNull();
  for (const lookup of lookups) expect(lookup).not.toHaveBeenCalled();
});

it('keeps declared ports, dependencies and access without any product verification state', () => {
  const inspect = vi.spyOn(api, 'inspectDataProduct');
  const product = entity('dataProduct', {
    inputs: [{ portId: { value: 'input' }, data: { event: { id: id('ordered') } } }],
    outputs: [
      {
        portId: { value: 'output' },
        contract: { connectionId: { value: 'receipt-contract' } },
        derivedFrom: { inputs: [{ inputPortId: { value: 'input' } }] },
        access: [{ connectionId: { value: 'access-a' }, operation: { providerExposure: { id: id('provider') } } }],
      },
    ],
  });
  render(<DataProductInspector entity={product} />);
  expect(screen.getByText(/"ordered"/)).toBeTruthy();
  expect(screen.getByText(/"receipt-contract"/)).toBeTruthy();
  expect(screen.getByText(/"inputPortId"/)).toBeTruthy();
  expect(screen.getByText('access-a')).toBeTruthy();
  expect(screen.getByText(/"provider"/)).toBeTruthy();
  expect(screen.queryByText(/backend|Checked context|Unchecked selection/i)).toBeNull();
  expect(inspect).not.toHaveBeenCalled();
});

it('lets readers switch captured type files without editing or compiling them', async () => {
  const files = [
    { path: 'a.proto', content: 'message A {}' },
    { path: 'b.proto', content: 'message B {}' },
  ];
  const { rerender } = render(<TypeLibrarySources entity={entity('typeLibrary', { files })} />);
  await selectOption('Source file', 'b.proto');
  const source = screen.getByRole('textbox', { name: 'Source of b.proto' });
  expect(source).toHaveProperty('readOnly', true);
  expect(source).toHaveProperty('value', 'message B {}');
  expect(screen.queryByRole('button', { name: 'Compile' })).toBeNull();
  rerender(<TypeLibrarySources entity={entity('typeLibrary', { files: files.slice(0, 1) })} />);
  expect(screen.queryByRole('combobox')).toBeNull();
  expect(screen.getByText('a.proto')).toBeTruthy();
  expect(screen.getByRole('textbox')).toHaveProperty('value', 'message A {}');
});

it('keeps the hosted UI on the board selectable without offering human interaction checks', () => {
  const onSelect = vi.fn();
  const ui = { id: id('portal') };
  const model = buildModel([
    { component: { id: id('shop'), uiHostings: [{ connectionId: { value: 'hosting' }, ui }] } },
    { ui },
  ]);
  render(<UiHostingDetails entity={model.entities[0]} model={model} onSelect={onSelect} />);
  expect(screen.getByText('hosting')).toBeTruthy();
  fireEvent.click(screen.getByRole('button', { name: 'shop/portal@1' }));
  expect(onSelect).toHaveBeenCalledWith(model.entities[1].key);
  expect(screen.queryByRole('combobox')).toBeNull();
  expect(screen.queryByRole('button', { name: 'Check selected interaction' })).toBeNull();
});

it('links to the captured record source without linking to a Studio record page', () => {
  const onSelect = vi.fn();
  const document = { id: id('terms') };
  const model = buildModel([{ document }]);
  const data = { log: { value: 'policy' }, recordId: { value: '003' }, source: { document } };
  render(
    <RecordAnnotationDetails
      annotation={{ type: 'RecordAnnotation', data }}
      model={model}
      namespace="shop"
      onSelect={onSelect}
    />,
  );
  expect(screen.getByText('003')).toBeTruthy();
  fireEvent.click(screen.getByRole('button', { name: 'document:shop/terms@1' }));
  expect(onSelect).toHaveBeenCalledWith(model.entities[0].key);
  expect(screen.queryByRole('link', { name: 'Open record page' })).toBeNull();
});

it('keeps the details of a captured slice visible with no history, empty scenario or repair tabs', () => {
  const model = buildModel([{ commandSlice: { id: id('place'), title: 'Place order', doc: 'Records the order.' } }]);
  render(<Inspector entity={model.entities[0]} model={model} onClose={vi.fn()} onSelect={vi.fn()} tab="history" />);
  expect(screen.getByText('Records the order.')).toBeDefined();
  expect(screen.queryByRole('tablist')).toBeNull();
  expect(screen.queryByRole('button', { name: 'Copy context' })).toBeNull();
});

it('reclaims the slice panel when there are no captured fields, findings, stories or scenarios', () => {
  const model = buildModel([
    { command: { id: id('submit'), title: 'Submit' } },
    { commandSlice: { id: id('place'), title: 'Place order', command: { command: { id: id('submit') } } } },
  ]);
  render(<SliceBoard model={model} selections={[]} onSelect={vi.fn()} />, { wrapper: withNuqsTestingAdapter() });
  expect(screen.getByRole('button', { name: 'Slice: Place order' })).toBeDefined();
  expect(screen.queryByRole('region', { name: 'Slice details' })).toBeNull();
  expect(screen.queryByRole('button', { name: /Open scenarios/ })).toBeNull();
  expect(screen.queryByRole('combobox', { name: 'Slice' })).toBeNull();
});

it('retains relative references as text and leaves valid external links usable', () => {
  const type = 'type.googleapis.com/trogonatlas.annotation.v1alpha1.LinkAnnotation';
  const metadata = [
    { '@type': type, url: '/docs/terms', title: 'Terms' },
    { '@type': type, url: 'https://example.org/policy', title: 'Policy' },
  ];
  const model = buildModel([{ event: { id: id('ordered'), metadata } }]);
  render(<Inspector entity={model.entities[0]} model={model} onClose={vi.fn()} onSelect={vi.fn()} />);
  expect(screen.getByText('/docs/terms')).toBeDefined();
  expect(screen.getByRole('link').getAttribute('href')).toBe('https://example.org/policy');
});
