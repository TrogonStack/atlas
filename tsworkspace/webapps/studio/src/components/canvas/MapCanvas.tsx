import {
  Background,
  BackgroundVariant,
  Controls,
  type Edge,
  type Node,
  type NodeTypes,
  ReactFlow,
} from '@xyflow/react';
import { useMemo, type ReactNode } from 'react';
import type { SelectedEdge, Selection } from '@/components/canvas/Board';
import { OverviewEmptyState, OverviewLegend } from '@/components/OverviewBoardParts';
import type { BoardEdgeData } from '@/lib/layout';
import type { Entity } from '@/lib/model';

export interface MapSelectionProps {
  selections: Selection[];
  onSelect: (key: string | undefined, occId?: string, additive?: boolean) => void;
  onSelectEdge?: (edge: SelectedEdge, additive?: boolean) => void;
}

interface MapCanvasProps extends MapSelectionProps {
  view: 'contexts' | 'chart';
  nodes: Node[];
  edges: Edge<BoardEdgeData>[];
  nodeTypes: NodeTypes;
  children: ReactNode;
}

function entityOf(node: Node) {
  return (node.data as { entity?: Entity }).entity;
}

export function MapCanvas({
  view,
  nodes,
  edges,
  nodeTypes,
  selections,
  onSelect,
  onSelectEdge,
  children,
}: MapCanvasProps) {
  const displayNodes = useMemo(() => {
    const keys = new Set(selections.flatMap((s) => (s.type === 'entity' ? [s.key] : [])));
    return nodes.map((node) => {
      // Both layouts have fixed sizes. Keep them through selection and validation
      // updates so React Flow never hides the cards while waiting for a resize.
      const { width, height } = node.style ?? {};
      const measured = typeof width === 'number' && typeof height === 'number' ? { width, height } : node.measured;
      const entity = entityOf(node);
      if (!entity) return { ...node, measured, focusable: false };
      const selected = keys.has(entity.key);
      return {
        ...node,
        measured,
        selected,
        ariaLabel: entity.title,
        ariaRole: 'button' as const,
        domAttributes: { 'data-map-key': entity.key, 'aria-pressed': selected },
      };
    });
  }, [nodes, selections]);
  const displayEdges = useMemo(() => {
    const ids = new Set(selections.flatMap((s) => (s.type === 'edge' ? [s.id] : [])));
    return edges.map((edge) => {
      const selected = ids.has(edge.id);
      const data = edge.data;
      return {
        ...edge,
        selected,
        ariaRole: 'button' as const,
        domAttributes: { 'data-map-edge': edge.id, 'aria-pressed': selected },
        ariaLabel: data && `${data.source.title} ${data.relation} ${data.target.title}`,
        style: selected ? { ...edge.style, strokeWidth: 3.5, stroke: 'var(--primary)' } : edge.style,
      };
    });
  }, [edges, selections]);

  if (nodes.length === 0) {
    return (
      <div className="flex h-full flex-col overflow-y-auto px-4 py-3 sm:p-6">
        <OverviewEmptyState view={view} />
      </div>
    );
  }

  return (
    <div className="relative h-full w-full">
      <ReactFlow
        nodes={displayNodes}
        edges={displayEdges}
        nodeTypes={nodeTypes}
        fitView
        minZoom={0.05}
        proOptions={{ hideAttribution: true }}
        onNodeClick={(event, node) => {
          const entity = entityOf(node);
          if (entity) onSelect(entity.key, undefined, event.metaKey || event.ctrlKey || event.shiftKey);
        }}
        onEdgeClick={(event, edge) => {
          if (edge.data)
            onSelectEdge?.({ id: edge.id, data: edge.data }, event.metaKey || event.ctrlKey || event.shiftKey);
        }}
        onKeyDownCapture={(event) => {
          if (event.key !== 'Enter' && event.key !== ' ') return;
          const target = event.target;
          if (!(target instanceof Element)) return;
          const key = target.getAttribute('data-map-key');
          const edgeId = target.getAttribute('data-map-edge');
          if (!key && !edgeId) return;
          event.preventDefault();
          event.stopPropagation();
          if (event.repeat) return;
          const additive = event.metaKey || event.ctrlKey || event.shiftKey;
          if (key) onSelect(key, undefined, additive);
          else {
            const edge = edges.find((e) => e.id === edgeId);
            if (edge?.data) onSelectEdge?.({ id: edge.id, data: edge.data }, additive);
          }
        }}
        onPaneClick={() => onSelect(undefined)}
        nodesConnectable={false}
        nodesDraggable={false}
        elevateNodesOnSelect={false}
      >
        <Background variant={BackgroundVariant.Dots} gap={18} size={1.2} color="#d4d4d8" />
        <Controls showInteractive={false} />
      </ReactFlow>
      <OverviewLegend>{children}</OverviewLegend>
    </div>
  );
}
