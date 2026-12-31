export const tableClass = {
  card: 'overflow-hidden rounded-xl border border-border bg-card shadow-xs',
  table: 'w-full border-collapse text-sm',
  head: 'bg-muted/40',
  th: 'px-4 py-2.5 text-left text-[13px] font-medium text-muted-foreground',
  row: 'border-b border-border/60 align-top last:border-b-0 hover:bg-accent/40',
  cell: 'px-4 py-3 text-sm',
  chip: 'inline-flex items-center rounded-md border border-border bg-muted/50 px-1.5 py-0.5 font-mono text-xs font-medium',
} as const;
