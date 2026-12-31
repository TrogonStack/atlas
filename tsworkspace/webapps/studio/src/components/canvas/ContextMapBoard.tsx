import { Handle, type NodeProps, type NodeTypes, Position } from '@xyflow/react';
import { GitBranch } from 'lucide-react';
import { useMemo } from 'react';
import { MapCanvas, type MapSelectionProps } from '@/components/canvas/MapCanvas';
import { buildContextMap, CONTEXT_MAP_H, CONTEXT_MAP_W, type ContextMapNodeData } from '@/lib/contextmap';
import type { Model } from '@/lib/model';
import { cn } from '@/lib/utils';
import { typedNode } from './nodeTypes';

const handleClass = '!h-1.5 !w-1.5 !border-0 !bg-fuchsia-400/80';

function ContextMapNode({ data, selected }: NodeProps & { data: ContextMapNodeData }) {
  return (
    <div
      style={{ width: CONTEXT_MAP_W, height: CONTEXT_MAP_H }}
      className={cn(
        'cursor-pointer overflow-hidden rounded-lg border-2 border-fuchsia-300 bg-fuchsia-50 px-3 py-2 shadow-[3px_4px_0_rgba(0,0,0,0.06)]',
        selected && 'ring-2 ring-ring',
      )}
    >
      <Handle id="in" type="target" position={Position.Left} className={handleClass} />
      <Handle id="out" type="source" position={Position.Right} className={handleClass} />
      <div className="flex items-center gap-2">
        <GitBranch className="h-3.5 w-3.5 shrink-0 text-fuchsia-700" />
        <span className="min-w-0 truncate text-xs font-semibold text-fuchsia-950">{data.entity.title}</span>
      </div>
      <div className="mt-1 truncate font-mono text-[10px] text-fuchsia-700/75">{data.entity.id.namespace}</div>
      <div className="mt-1.5 flex gap-1.5 text-[9px] font-semibold uppercase text-fuchsia-800">
        <span className="rounded bg-white/70 px-1.5 py-0.5">in {data.inbound}</span>
        <span className="rounded bg-white/70 px-1.5 py-0.5">out {data.outbound}</span>
      </div>
    </div>
  );
}

const nodeTypes: NodeTypes = {
  contextMapNode: typedNode(ContextMapNode),
};

export function ContextMapBoard({ model, ...selection }: MapSelectionProps & { model: Model }) {
  const { nodes, edges } = useMemo(() => buildContextMap(model), [model]);
  return (
    <MapCanvas view="contexts" nodes={nodes} edges={edges} nodeTypes={nodeTypes} {...selection}>
      <div className="flex items-center gap-1.5">
        <span className="inline-block h-0.5 w-4 bg-fuchsia-400" />
        published events into subscription views
      </div>
    </MapCanvas>
  );
}
