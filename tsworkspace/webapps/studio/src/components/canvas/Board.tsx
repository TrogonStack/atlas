import {
  Background,
  BackgroundVariant,
  Controls,
  MiniMap,
  type Node,
  type NodeChangeset,
  type NodeTypes,
  ReactFlow,
  useReactFlow,
} from '@xyflow/react';
import { Layers } from 'lucide-react';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { BoardEmptyState } from '@/components/ui/empty-state';
import { Select } from '@/components/ui/select';
import type { BranchStatus } from '@/lib/branch';
import { activeSnapshot } from '@/lib/snapshot';
import { scenarioOverlayKeys } from '@/lib/board-outcomes';
import type { BoardEdgeData, LaneData, StickyData } from '@/lib/layout';
import type { Model, ScenarioView, SliceView } from '@/lib/model';
import { latestSliceBySlug, slugKey } from '@/lib/model';
import { layoutBoards } from '@/lib/multiboard';
import { BoardTopRight } from './BoardTopRight';
import { FitBoardOnResize } from './FitBoardOnResize';
import { typedNode } from './nodeTypes';
import {
  BandNode,
  ContextHeaderNode,
  EventModelHeaderNode,
  GapHeaderNode,
  kindStyle,
  LaneNode,
  SliceHeaderNode,
  StickyNode,
  StoryboardHeaderNode,
} from './StickyNode';
import { type FocusRequest, useFocusNode } from './useFocusNode';
import { usePersistedViewport } from './usePersistedViewport';

function wantsScenarios(target: EventTarget | null): boolean {
  return target instanceof Element && Boolean(target.closest('[data-open-scenarios]'));
}

function scenarioOptionValue(sliceKey: string, scenario: ScenarioView, index: number): string {
  if (scenario.id) return `${sliceKey}#id:${scenario.id}`;
  if (scenario.title) return `${sliceKey}#title:${scenario.title}`;
  return `${sliceKey}#index:${index}`;
}

function scenarioOptions(model: Model) {
  const counts = new Map<string, number>();
  const options = [...latestSliceBySlug(model).values()].flatMap((slice) =>
    slice.scenarios.map((scenario, index) => {
      const title = scenario.title || scenario.id || `scenario ${index + 1}`;
      const label = `${slice.entity.title}: ${title}`;
      const qualified = `${slice.entity.title} (${kindStyle(slice.kind).label}): ${title}`;
      for (const name of [label, qualified]) counts.set(name, (counts.get(name) ?? 0) + 1);
      return { value: scenarioOptionValue(slice.entity.key, scenario, index), label, qualified, slice, scenario };
    }),
  );
  const items = [{ value: '', label: 'None' }];
  for (const { value, label, qualified, slice, scenario } of options) {
    const { namespace, slug } = slice.entity.id;
    const detail = scenario.id ? `${namespace}/${slug}, ${scenario.id}` : `${namespace}/${slug}`;
    items.push({
      value,
      label: counts.get(label) === 1 ? label : counts.get(qualified) === 1 ? qualified : `${qualified} (${detail})`,
    });
  }
  return items;
}

function scenarioOverlayUsesIndex(overlay: string): boolean {
  const marker = overlay.indexOf('#');
  return marker >= 0 && overlay.slice(marker).startsWith('#index:');
}

function sameScenarioChoices(left: { value: string }[], right: { value: string }[]): boolean {
  return left.length === right.length && left.every((choice, index) => choice.value === right[index]?.value);
}

function overlayScenario(model: Model, overlay: string): { slice: SliceView; scenario: ScenarioView } | undefined {
  if (!overlay) return undefined;
  for (const slice of latestSliceBySlug(model).values()) {
    const index = slice.scenarios.findIndex(
      (scenario, i) => scenarioOptionValue(slice.entity.key, scenario, i) === overlay,
    );
    const scenario = index >= 0 ? slice.scenarios[index] : undefined;
    if (scenario) return { slice, scenario };
  }
  return undefined;
}

const nodeTypes: NodeTypes = {
  sticky: typedNode(StickyNode),
  lane: typedNode(LaneNode),
  sliceHeader: typedNode(SliceHeaderNode),
  storyboardHeader: typedNode(StoryboardHeaderNode),
  eventModelHeader: typedNode(EventModelHeaderNode),
  gapHeader: typedNode(GapHeaderNode),
  band: typedNode(BandNode),
  contextHeader: typedNode(ContextHeaderNode),
};

const REVIEW_OUTLINE: Record<BranchStatus, string> = {
  added: '#059669',
  changed: '#0284c7',
  deleted: '#71717a',
  conflict: '#dc2626',
};

const MINIMAP_COLORS: Record<string, string> = {
  event: '#fb923c',
  command: '#38bdf8',
  readModel: '#34d399',
  processor: '#a78bfa',
  ui: '#e4e4e7',
  persona: '#fde68a',
  screen: '#99f6e4',
  term: '#d9f99d',
  ambiguity: '#fecdd3',
  schema: '#e2e8f0',
  project: '#cffafe',
};

export interface SelectedEdge {
  id: string;
  data: BoardEdgeData;
}

// One unified selection list: entities (by key, optionally pinned to a board
// occurrence) and connections, mixable via modifier-click.
export type Selection =
  | { type: 'entity'; key: string; occId?: string; instanceUid?: string; momentKey?: string }
  | { type: 'edge'; id: string; data: BoardEdgeData };

export function Board({
  model,
  layout = layoutBoards,
  selections,
  onSelect,
  onSelectEdge,
  focus,
  branchStatusLookup,
  reviewChanges,
  onOpenSliceScenarios,
}: {
  model: Model;
  layout?: typeof layoutBoards;
  selections: Selection[];
  onSelect: (
    key: string | undefined,
    occId?: string,
    additive?: boolean,
    instance?: string,
    momentKey?: string,
  ) => void;
  onSelectEdge: (edge: SelectedEdge, additive?: boolean) => void;
  focus?: FocusRequest;
  /** BADGES (Phase 3: Studio): stamped onto matching `sticky` nodes below the layout memo. */
  branchStatusLookup?: Map<string, BranchStatus>;
  /** Offline review uses exact entity keys. Two pinned versions can have different changes. */
  reviewChanges?: ReadonlyMap<string, BranchStatus>;
  onOpenSliceScenarios?: (key: string) => void;
}) {
  const artifact = Boolean(reviewChanges || activeSnapshot());
  const { nodes: layoutNodes, edges } = useMemo(
    () => layout(model, { omitEmptyLanes: artifact }),
    [layout, model, artifact],
  );
  const [overlay, setOverlay] = useState<string>('');
  const scenarioChoices = useMemo(() => scenarioOptions(model), [model]);
  const previousScenarioChoices = useRef(scenarioChoices);
  useEffect(() => {
    const previous = previousScenarioChoices.current;
    previousScenarioChoices.current = scenarioChoices;
    if (!overlay) return;
    if (!scenarioChoices.some((choice) => choice.value === overlay)) {
      setOverlay('');
      return;
    }
    // Index is only a snapshot position. A live insert can keep the same
    // `#index:N` value on a different untitled scenario, so clear unless the
    // choice list is unchanged.
    if (scenarioOverlayUsesIndex(overlay) && !sameScenarioChoices(previous, scenarioChoices)) {
      setOverlay('');
    }
  }, [overlay, scenarioChoices]);
  const selectedOverlay = useMemo(() => overlayScenario(model, overlay), [model, overlay]);
  const overlayKeys = useMemo(
    () => (selectedOverlay ? scenarioOverlayKeys(selectedOverlay.slice, selectedOverlay.scenario) : undefined),
    [selectedOverlay],
  );
  const overlayReject = selectedOverlay?.scenario.reject;
  // Apply badges after layout so a change in review status never moves a node.
  const nodes = useMemo(() => {
    if (!reviewChanges?.size && !branchStatusLookup?.size) return layoutNodes;
    return layoutNodes.map((n) => {
      const entity = (n.data as { entity?: StickyData['entity'] }).entity;
      if (!entity || (!reviewChanges && n.type !== 'sticky')) return n;
      const branchStatus = reviewChanges
        ? reviewChanges.get(entity.key)
        : branchStatusLookup?.get(slugKey(entity.kind, entity.id));
      if (!branchStatus) return n;
      return {
        ...n,
        data: { ...n.data, branchStatus },
        style: reviewChanges
          ? { ...n.style, outline: `3px solid ${REVIEW_OUTLINE[branchStatus]}`, outlineOffset: 2, borderRadius: 6 }
          : n.style,
      };
    });
  }, [layoutNodes, branchStatusLookup, reviewChanges]);
  const { fitView } = useReactFlow();
  useFocusNode(focus, nodes, 'sticky');
  const viewportKey = `${typeof window === 'undefined' ? 'board' : window.location.pathname}:board`;
  const { onMoveEnd, restored } = usePersistedViewport(viewportKey, !focus && !artifact);

  // Focus set for the selection: explicitly selected connections plus every
  // connection touching a selected sticky, and the stickies on either end.
  // Selecting a sticky dims unrelated stickies and connections the same way
  // selecting a connection already dims unrelated connections, so the flow
  // in and out of the selection reads at a glance.
  const focusSets = useMemo(() => {
    if (overlayKeys) {
      const litNodeIds = new Set<string>();
      for (const n of nodes) {
        if (n.type !== 'sticky') continue;
        const entity = (n.data as StickyData).entity;
        if (overlayKeys.has(slugKey(entity.kind, entity.id))) litNodeIds.add(n.id);
      }
      const litEdgeIds = new Set<string>();
      for (const e of edges) {
        if (litNodeIds.has(e.source) && litNodeIds.has(e.target)) litEdgeIds.add(e.id);
      }
      return { selectedEdgeIds: new Set<string>(), litEdgeIds, litNodeIds, dimStickies: true };
    }
    const entitySel = selections.filter((s): s is Extract<Selection, { type: 'entity' }> => s.type === 'entity');
    const selectedEdgeIds = new Set(selections.filter((s) => s.type === 'edge').map((s) => s.id));
    const occIds = new Set(entitySel.filter((s) => s.occId).map((s) => s.occId));
    const keysWithoutOcc = new Set(entitySel.filter((s) => !s.occId).map((s) => s.key));
    const stickyIds = new Set<string>();
    for (const n of nodes) {
      if (n.type !== 'sticky') continue;
      if (occIds.has(n.id) || keysWithoutOcc.has((n.data as StickyData).entity.key)) stickyIds.add(n.id);
    }
    if (stickyIds.size === 0 && selectedEdgeIds.size === 0) return undefined;
    const litEdgeIds = new Set(selectedEdgeIds);
    const litNodeIds = new Set(stickyIds);
    for (const e of edges) {
      if (stickyIds.has(e.source) || stickyIds.has(e.target)) litEdgeIds.add(e.id);
      if (litEdgeIds.has(e.id)) {
        litNodeIds.add(e.source);
        litNodeIds.add(e.target);
      }
    }
    // Stickies only dim for sticky selections: a connection-only selection
    // keeps the historical edges-fade-nodes-stay behavior.
    return { selectedEdgeIds, litEdgeIds, litNodeIds, dimStickies: stickyIds.size > 0 };
  }, [nodes, edges, selections, overlayKeys]);

  const displayEdges = useMemo(() => {
    if (!focusSets) return edges;
    return edges.map((e) => {
      if (!focusSets.litEdgeIds.has(e.id)) return { ...e, style: { ...e.style, opacity: 0.15 } };
      const emphasized = focusSets.selectedEdgeIds.has(e.id);
      return { ...e, style: { ...e.style, strokeWidth: emphasized ? 3.5 : 2.5 }, zIndex: 20 };
    });
  }, [edges, focusSets]);

  // Node ids are temporal occurrences (`entityKey@col`); only the clicked
  // occurrence highlights; its twins are different moments in time. Slice
  // and storyboard headers are one-per-entity, so they highlight by key.
  const displayNodes = useMemo(() => {
    const entitySel = selections.filter((s): s is Extract<Selection, { type: 'entity' }> => s.type === 'entity');
    const keys = new Set(entitySel.map((s) => s.key));
    const occIds = new Set(entitySel.filter((s) => s.occId).map((s) => s.occId));
    const keysWithoutOcc = new Set(entitySel.filter((s) => !s.occId).map((s) => s.key));
    const dimStickies = focusSets?.dimStickies ?? false;
    return nodes.map((n) => {
      if (n.type === 'sticky') {
        const entityKey = (n.data as StickyData).entity.key;
        const selected = occIds.has(n.id) || keysWithoutOcc.has(entityKey);
        const dimmed = dimStickies && !focusSets?.litNodeIds.has(n.id);
        return dimmed ? { ...n, selected, style: { ...n.style, opacity: 0.15 } } : { ...n, selected, style: n.style };
      }
      if (n.type === 'sliceHeader' || n.type === 'storyboardHeader' || n.type === 'eventModelHeader')
        return { ...n, selected: keys.has((n.data as StickyData).entity.key) };
      if (n.type === 'contextHeader') {
        const entity = (n.data as { entity?: { key: string } }).entity;
        return entity ? { ...n, selected: keys.has(entity.key) } : n;
      }
      if (n.type === 'lane') {
        const entity = (n.data as LaneData).entity;
        // Selection via data, not ReactFlow's selected flag, so
        // elevateNodesOnSelect never lifts a lane above the stickies.
        return entity ? { ...n, data: { ...n.data, selected: keys.has(entity.key) } } : n;
      }
      return n;
    });
  }, [nodes, selections, focusSets]);

  // Controlled React Flow still needs onNodesChange to apply its own changes
  // (measured dimensions, selection). Positions stay owned by the layout
  // engine: dragging is off so a sticky can only move programmatically.
  const [rfNodes, setRfNodes] = useState(displayNodes);
  useEffect(() => {
    setRfNodes((previous) => {
      if (previous === displayNodes) return previous;
      // Clearing measurements on a badge or selection update makes React Flow
      // observe the same nodes again during its resize notification.
      const byId = new Map(previous.map((node) => [node.id, node]));
      return displayNodes.map((node) => {
        const old = byId.get(node.id);
        if (!old?.measured || old.type !== node.type || old.width !== node.width || old.height !== node.height)
          return node;
        return { ...node, measured: old.measured };
      });
    });
  }, [displayNodes]);
  const onNodesChange = useCallback((changes: NodeChangeset<Node>) => {
    setRfNodes((nds) => changes.applyTo(nds));
  }, []);

  const previousFocus = useRef<FocusRequest | undefined>(undefined);
  const previousLayout = useRef(nodes);
  useEffect(() => {
    const previous = previousFocus.current;
    previousFocus.current = focus;
    const oldNodes = previousLayout.current;
    previousLayout.current = nodes;
    const layoutChanged =
      oldNodes.length !== nodes.length ||
      nodes.some((node, index) => {
        const old = oldNodes[index];
        return (
          !old ||
          old.id !== node.id ||
          old.type !== node.type ||
          old.parentId !== node.parentId ||
          old.hidden !== node.hidden ||
          old.position.x !== node.position.x ||
          old.position.y !== node.position.y ||
          (old.width ?? old.style?.width) !== (node.width ?? node.style?.width) ||
          (old.height ?? old.style?.height) !== (node.height ?? node.style?.height)
        );
      });
    const newFocus =
      focus &&
      (!previous ||
        focus.n !== previous.n ||
        focus.pending !== previous.pending ||
        (!focus.pending && !previous.pending && focus.key !== previous.key));
    if (focus?.pending || newFocus || (focus && !layoutChanged) || restored) return;
    if (nodes.length === 0) return;
    const t = setTimeout(() => fitView({ padding: 0.15, duration: 300 }), 50);
    return () => clearTimeout(t);
    // `nodes` is the layout output; depending on it (rather than `model`
    // alone) ensures we refit any time the rendered graph actually changes,
    // including dimension shifts that don't swap the model reference.
  }, [fitView, focus, nodes, restored]);

  if (artifact && nodes.length === 0) return <BoardEmptyState icon={Layers} title="No board elements in this model" />;
  return (
    <>
      {!reviewChanges && scenarioChoices.length > 1 && (
        <BoardTopRight>
          <div className="flex min-w-0 flex-wrap items-center justify-end gap-1.5">
            <Select
              aria-label="Scenario overlay"
              label="Scenario"
              items={scenarioChoices}
              value={overlay}
              onValueChange={setOverlay}
            />
            {overlayReject ? (
              <span className="wrap-anywhere rounded-md border border-border bg-card px-2 py-1 font-mono text-[10px] font-semibold text-red-700">
                rejects {overlayReject.reasonCode}
              </span>
            ) : null}
          </div>
        </BoardTopRight>
      )}
      <ReactFlow
        nodes={rfNodes}
        edges={displayEdges}
        nodeTypes={nodeTypes}
        fitView={!focus && !restored}
        minZoom={0.1}
        proOptions={{ hideAttribution: true }}
        onMoveEnd={onMoveEnd}
        onNodesChange={onNodesChange}
        onNodeClick={(e, node) => {
          const additive = e.metaKey || e.ctrlKey || e.shiftKey;
          if (node.type === 'sticky') {
            const d = node.data as StickyData;
            onSelect(d.entity.key, node.id, additive, d.instanceUid, d.moment?.key);
          } else if (
            node.type === 'sliceHeader' ||
            node.type === 'storyboardHeader' ||
            node.type === 'eventModelHeader'
          ) {
            const key = (node.data as StickyData).entity.key;
            onSelect(key, undefined, additive);
            if (node.type === 'sliceHeader' && wantsScenarios(e.target)) onOpenSliceScenarios?.(key);
          } else if (node.type === 'lane') {
            // Persona/stream lanes are entities; other lanes act like the pane.
            const entity = (node.data as LaneData).entity;
            onSelect(entity?.key, undefined, additive && Boolean(entity));
          } else if (node.type === 'contextHeader') {
            const entity = (node.data as { entity?: { key: string } }).entity;
            if (entity) onSelect(entity.key, undefined, additive);
          }
        }}
        onEdgeClick={(e, edge) => {
          const additive = e.metaKey || e.ctrlKey || e.shiftKey;
          onSelectEdge({ id: edge.id, data: edge.data as BoardEdgeData }, additive);
        }}
        onPaneClick={() => onSelect(undefined)}
        nodesConnectable={false}
        nodesDraggable={false}
        elevateNodesOnSelect
      >
        <Background variant={BackgroundVariant.Dots} gap={18} size={1.2} color="#d4d4d8" />
        <Controls showInteractive={false} />
        {artifact && <FitBoardOnResize watchHeight paused={selections.length > 0} />}
        {!artifact && (
          <MiniMap
            className="max-md:hidden"
            pannable
            zoomable
            nodeColor={(n) => {
              // Lanes give the minimap the board's shape; stickies are tiny at
              // this scale, so their stroke (below) does the color work.
              if (n.type === 'lane') return (n.data as LaneData).tint;
              if (n.type === 'sticky') return MINIMAP_COLORS[(n.data as StickyData).entity.kind] ?? '#d4d4d8';
              return 'transparent';
            }}
            nodeStrokeWidth={24}
            nodeStrokeColor={(n) =>
              n.type === 'sticky' ? (MINIMAP_COLORS[(n.data as StickyData).entity.kind] ?? '#d4d4d8') : 'transparent'
            }
          />
        )}
      </ReactFlow>
    </>
  );
}
