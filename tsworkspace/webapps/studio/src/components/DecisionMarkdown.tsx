import { type Components, Markdown } from '@pierre/words/react';
import { cn } from '@/lib/utils';

const EXTERNAL_HREF = /^<a\b[^>]*\shref="https?:/i;
const IMAGE_ALT = /\salt="([^"]*)"/i;

const components: Components = {
  a: (html) => (EXTERNAL_HREF.test(html) ? html.replace('<a ', '<a target="_blank" rel="noopener noreferrer" ') : html),
  img: (html) => {
    const alt = IMAGE_ALT.exec(html)?.[1] ?? '';
    return `<span data-markdown="img-alt">[image${alt ? `: ${alt}` : ''}]</span>`;
  },
};

const typography = [
  'flex min-w-0 flex-col gap-2 break-words text-sm leading-relaxed',
  '[&_[data-markdown=h1]]:text-sm [&_[data-markdown=h1]]:font-semibold',
  '[&_[data-markdown=h2]]:text-sm [&_[data-markdown=h2]]:font-semibold',
  '[&_[data-markdown=h3]]:text-sm [&_[data-markdown=h3]]:font-medium',
  '[&_[data-markdown=h4]]:text-sm [&_[data-markdown=h4]]:font-medium',
  '[&_[data-markdown=h5]]:text-xs [&_[data-markdown=h5]]:font-medium',
  '[&_[data-markdown=h6]]:text-xs [&_[data-markdown=h6]]:font-medium',
  '[&_[data-markdown=ul]]:list-disc [&_[data-markdown=ul]]:pl-5',
  '[&_[data-markdown=ol]]:list-decimal [&_[data-markdown=ol]]:pl-5',
  '[&_[data-markdown=a][href]]:text-primary [&_[data-markdown=a][href]]:underline [&_[data-markdown=a][href]]:underline-offset-2',
  '[&_[data-markdown=blockquote]]:border-l-2 [&_[data-markdown=blockquote]]:border-border [&_[data-markdown=blockquote]]:pl-3 [&_[data-markdown=blockquote]]:text-muted-foreground',
  '[&_[data-markdown=table]]:block [&_[data-markdown=table]]:max-w-full [&_[data-markdown=table]]:overflow-x-auto',
  '[&_[data-markdown=th]]:border [&_[data-markdown=th]]:border-border [&_[data-markdown=th]]:bg-muted/50 [&_[data-markdown=th]]:px-2 [&_[data-markdown=th]]:py-1 [&_[data-markdown=th]]:text-left [&_[data-markdown=th]]:font-medium',
  '[&_[data-markdown=td]]:border [&_[data-markdown=td]]:border-border [&_[data-markdown=td]]:px-2 [&_[data-markdown=td]]:py-1',
  '[&_[data-markdown=code]]:font-mono [&_[data-markdown=code]]:text-xs',
  '[&_p_[data-markdown=code]]:rounded [&_p_[data-markdown=code]]:bg-muted [&_p_[data-markdown=code]]:px-1 [&_p_[data-markdown=code]]:py-0.5',
  '[&_li_[data-markdown=code]]:rounded [&_li_[data-markdown=code]]:bg-muted [&_li_[data-markdown=code]]:px-1 [&_li_[data-markdown=code]]:py-0.5',
  '[&_pre]:overflow-x-auto [&_pre]:rounded-md [&_pre]:border [&_pre]:border-border [&_pre]:bg-muted/40 [&_pre]:p-3',
  '[&_[data-markdown=code-header]]:mb-1 [&_[data-markdown=code-header]]:font-mono [&_[data-markdown=code-header]]:text-[11px] [&_[data-markdown=code-header]]:text-muted-foreground',
  '[&_[data-markdown=hr]]:border-border',
].join(' ');

export function DecisionMarkdown({ children, className }: { children: string; className?: string }) {
  return (
    <Markdown
      mode="static"
      controls={false}
      lineNumbers={false}
      components={components}
      className={cn(typography, className)}
    >
      {children}
    </Markdown>
  );
}
