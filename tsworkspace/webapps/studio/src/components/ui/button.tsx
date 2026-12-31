import { cva, type VariantProps } from 'class-variance-authority';
import type * as React from 'react';
import { cn } from '@/lib/utils';

export const buttonVariants = cva(
  [
    'inline-flex items-center justify-center gap-2 rounded-lg text-sm font-medium whitespace-nowrap select-none [&_svg]:size-4 [&_svg]:shrink-0',
    'focus-visible:ring-4 focus-visible:ring-ring/15 focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-ring',
    'disabled:pointer-events-none disabled:opacity-50 disabled:shadow-none motion-safe:transition-[background-color,border-color,color,box-shadow,filter]',
  ],
  {
    variants: {
      variant: {
        default:
          'border border-foreground/10 bg-primary text-primary-foreground shadow-sm inset-shadow-2xs inset-shadow-white/20 hover:brightness-95 active:brightness-90',
        secondary: 'bg-secondary text-secondary-foreground shadow-xs hover:bg-accent active:bg-border',
        outline:
          'border border-input bg-card text-card-foreground shadow-sm shadow-black/5 hover:border-muted-foreground/60 hover:bg-muted/60 active:bg-muted data-[popup-open]:bg-muted',
        ghost: 'hover:bg-accent hover:text-accent-foreground active:bg-border/70',
      },
      size: {
        default: 'h-10 px-4 py-2 sm:h-9',
        sm: 'h-8 rounded-md px-3 text-xs',
        icon: 'h-8 w-8',
      },
    },
    compoundVariants: [
      {
        variant: ['default', 'secondary', 'outline'],
        className: 'active:shadow-none active:inset-shadow-xs active:inset-shadow-black/10',
      },
      {
        variant: ['secondary', 'outline', 'ghost'],
        className: 'aria-pressed:bg-accent aria-pressed:text-primary',
      },
    ],
    defaultVariants: { variant: 'default', size: 'default' },
  },
);

export function Button({
  className,
  variant,
  size,
  ...props
}: React.ComponentProps<'button'> & VariantProps<typeof buttonVariants>) {
  return <button className={cn(buttonVariants({ variant, size, className }))} {...props} />;
}
