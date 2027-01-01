import { Search } from 'lucide-react';
import type * as React from 'react';
import { cn } from '@/lib/utils';

export const inputClass = cn(
  'flex h-10 w-full min-w-0 rounded-lg border border-input bg-card px-3 py-1 text-base text-foreground shadow-xs sm:h-9 sm:text-sm',
  'caret-primary placeholder:text-muted-foreground hover:border-muted-foreground/60',
  'focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/15 focus-visible:outline-hidden',
  'disabled:cursor-not-allowed disabled:border-input disabled:bg-muted disabled:opacity-60 disabled:shadow-none',
  'motion-safe:transition-[background-color,border-color,box-shadow]',
);

export function Input({ className, ...props }: React.ComponentProps<'input'>) {
  return <input className={cn(inputClass, className)} {...props} />;
}

export function Textarea({ className, ...props }: React.ComponentProps<'textarea'>) {
  return (
    <textarea
      className={cn(inputClass, 'h-auto min-h-20 resize-y py-2.5 leading-relaxed sm:h-auto', className)}
      {...props}
    />
  );
}

export function SearchInput({
  className,
  containerClassName,
  ...props
}: React.ComponentProps<'input'> & { containerClassName?: string }) {
  return (
    <div className={cn('group/search relative w-full sm:w-64', containerClassName)}>
      <Search
        aria-hidden="true"
        className="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-muted-foreground group-focus-within/search:text-primary motion-safe:transition-colors"
      />
      <Input className={cn('pl-9', className)} {...props} />
    </div>
  );
}
