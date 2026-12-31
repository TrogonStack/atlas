import { useReactFlow, useViewportStore } from '@xyflow/react';
import { useEffect, useRef } from 'react';

/** React Flow fits on mount. Refit when a panel or phone rotation changes the usable canvas. */
export function FitBoardOnResize({ watchHeight = false, paused = false }: { watchHeight?: boolean; paused?: boolean }) {
  const width = useViewportStore((state) => state.width);
  const height = useViewportStore((state) => state.height);
  const previous = useRef({ width, height });
  const { fitView } = useReactFlow();
  useEffect(() => {
    const last = previous.current;
    previous.current = { width, height };
    if (paused || !last.width || !last.height || !width || !height) return;
    if (last.width !== width || (watchHeight && last.height !== height)) void fitView();
  }, [width, height, watchHeight, paused, fitView]);
  return null;
}
