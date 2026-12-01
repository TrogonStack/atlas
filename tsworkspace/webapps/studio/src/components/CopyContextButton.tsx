import { AlertCircle, Check, Copy } from 'lucide-react';
import { useEffect, useState } from 'react';
import { Button } from '@/components/ui/button';
import { cn } from '@/lib/utils';

// navigator.clipboard requires a secure context; *.orb.local is plain http,
// so fall back to the hidden-textarea trick when it is unavailable.
async function copyText(text: string): Promise<boolean> {
  if (navigator.clipboard?.writeText) {
    try {
      await navigator.clipboard.writeText(text);
      return true;
    } catch {
      // fall through
    }
  }
  const ta = document.createElement('textarea');
  ta.value = text;
  ta.style.position = 'fixed';
  ta.style.opacity = '0';
  document.body.appendChild(ta);
  try {
    ta.select();
    return document.execCommand?.('copy') ?? false;
  } catch {
    return false;
  } finally {
    ta.remove();
  }
}

type CopyState = 'idle' | 'copied' | 'manual' | 'failed';

export function CopyContextButton({
  getText,
  label = 'Copy context',
  copiedLabel = 'Copied',
  manualCopyTargetId,
  title,
  className,
}: {
  getText: () => string;
  label?: string;
  copiedLabel?: string;
  manualCopyTargetId?: string;
  title?: string;
  className?: string;
}) {
  const [state, setCopyState] = useState<CopyState>('idle');
  useEffect(() => {
    if (state === 'idle') return;
    const timer = setTimeout(() => setCopyState('idle'), state === 'copied' ? 1500 : 2500);
    return () => clearTimeout(timer);
  }, [state]);
  return (
    <Button
      variant="outline"
      size="sm"
      className={cn('w-full', className)}
      title={title}
      onClick={async () => {
        const ok = await copyText(getText());
        if (!ok && manualCopyTargetId) {
          const target = document.getElementById(manualCopyTargetId);
          const selection = window.getSelection();
          if (target && selection) {
            const range = document.createRange();
            range.selectNodeContents(target);
            selection.removeAllRanges();
            selection.addRange(range);
            setCopyState('manual');
            return;
          }
        }
        setCopyState(ok ? 'copied' : 'failed');
      }}
    >
      {state === 'copied' ? <Check /> : state === 'failed' ? <AlertCircle /> : <Copy />}
      {state === 'copied'
        ? copiedLabel
        : state === 'failed'
          ? 'Copy failed'
          : state === 'manual'
            ? 'Press Ctrl+C or ⌘C to copy'
            : label}
    </Button>
  );
}
