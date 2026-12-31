import { Checkbox as BaseCheckbox } from '@base-ui/react/checkbox';
import { Check } from 'lucide-react';
import type * as React from 'react';
import { cn } from '@/lib/utils';

export function Checkbox({ className, ...props }: React.ComponentProps<typeof BaseCheckbox.Root>) {
  return (
    <BaseCheckbox.Root
      className={cn(
        'relative inline-flex size-4 shrink-0 cursor-pointer items-center justify-center rounded-sm border border-muted-foreground/80 bg-card shadow-xs pointer-coarse:size-5',
        'after:absolute after:-inset-1 pointer-coarse:after:-inset-2.5',
        'hover:border-primary active:shadow-none data-[checked]:border-primary data-[checked]:bg-primary data-[checked]:text-primary-foreground',
        'focus-visible:ring-4 focus-visible:ring-ring/15 focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-ring',
        'data-[disabled]:cursor-not-allowed data-[disabled]:opacity-50 motion-safe:transition-[background-color,border-color,box-shadow]',
        className,
      )}
      {...props}
    >
      <BaseCheckbox.Indicator>
        <Check className="size-3.5" strokeWidth={3} aria-hidden />
      </BaseCheckbox.Indicator>
    </BaseCheckbox.Root>
  );
}
