import { Select as BaseSelect } from '@base-ui/react/select';
import { Check, ChevronDown } from 'lucide-react';
import { cn } from '@/lib/utils';
import { buttonVariants } from './button';
import { inputClass } from './input';

type Option = { value: string; label: string };
type OptionGroup = { id: string; label: string; items: readonly Option[] };

function SelectOption({ item, field }: { item: Option; field: boolean }) {
  return (
    <BaseSelect.Item
      value={item.value}
      label={item.label}
      className={cn(
        'grid cursor-pointer grid-cols-[1rem_minmax(0,1fr)] items-center gap-2 px-2 py-1.5 select-none outline-none',
        'data-[selected]:font-medium data-[highlighted]:bg-accent data-[highlighted]:text-accent-foreground',
        field ? 'min-h-10 rounded-lg sm:min-h-9' : 'min-h-10 rounded-md sm:min-h-8',
      )}
    >
      <BaseSelect.ItemIndicator className="col-start-1 row-start-1 text-primary">
        <Check className="size-4" strokeWidth={2.5} aria-hidden />
      </BaseSelect.ItemIndicator>
      <BaseSelect.ItemText className="col-start-2 row-start-1 wrap-anywhere">{item.label}</BaseSelect.ItemText>
    </BaseSelect.Item>
  );
}

export function Select({
  'aria-label': ariaLabel,
  id,
  variant = 'compact',
  className,
  portalClassName,
  disabled,
  label,
  items,
  value,
  onValueChange,
}: {
  'aria-label': string;
  id?: string;
  variant?: 'compact' | 'field';
  className?: string;
  portalClassName?: string;
  disabled?: boolean;
  label?: string;
  items: readonly Option[] | readonly OptionGroup[];
  value: string;
  onValueChange: (value: string) => void;
}) {
  const field = variant === 'field';
  return (
    <BaseSelect.Root<string>
      items={items}
      value={value}
      disabled={disabled}
      onValueChange={(next) => onValueChange(next ?? '')}
    >
      <BaseSelect.Trigger
        id={id}
        aria-label={ariaLabel}
        className={cn(
          field
            ? [
                inputClass,
                'items-center justify-between gap-2 text-left text-sm font-normal active:bg-muted/60 data-[popup-open]:border-ring data-[popup-open]:ring-3 data-[popup-open]:ring-ring/15',
              ]
            : buttonVariants({
                variant: 'outline',
                size: 'sm',
                className: 'gap-1.5 px-2.5 focus-visible:ring-0 focus-visible:-outline-offset-2 max-sm:h-10',
              }),
          'min-w-0 max-w-full',
          className,
        )}
      >
        {label && <span className="text-muted-foreground">{label}</span>}
        <BaseSelect.Value
          className={cn('truncate', !field && 'max-w-[22rem]', field && !value && 'text-muted-foreground')}
        />
        <BaseSelect.Icon className="shrink-0 text-muted-foreground data-[popup-open]:rotate-180 data-[popup-open]:text-primary motion-safe:transition-[rotate,color]">
          <ChevronDown className="size-4" aria-hidden />
        </BaseSelect.Icon>
      </BaseSelect.Trigger>
      <BaseSelect.Portal className={portalClassName}>
        <BaseSelect.Positioner
          align={field ? 'start' : 'end'}
          sideOffset={4}
          alignItemWithTrigger={false}
          className="z-20 outline-none"
        >
          <BaseSelect.Popup
            aria-label={ariaLabel}
            className={cn(
              'max-h-[min(20rem,var(--available-height))] min-w-[min(var(--anchor-width),var(--available-width))] max-w-[min(30rem,var(--available-width))] overflow-y-auto overscroll-contain scroll-py-1',
              'border border-border bg-card p-1 text-card-foreground shadow-lg shadow-black/10 outline-none',
              field ? 'rounded-xl text-sm' : 'rounded-lg text-xs',
            )}
          >
            {items.map((item) =>
              'items' in item ? (
                <BaseSelect.Group key={item.id} className="not-first:mt-1 not-first:border-t not-first:border-border">
                  <BaseSelect.GroupLabel className="px-2 py-2 font-medium wrap-anywhere text-muted-foreground">
                    {item.label}
                  </BaseSelect.GroupLabel>
                  {item.items.map((option) => (
                    <SelectOption key={option.value} item={option} field={field} />
                  ))}
                </BaseSelect.Group>
              ) : (
                <SelectOption key={item.value} item={item} field={field} />
              ),
            )}
          </BaseSelect.Popup>
        </BaseSelect.Positioner>
      </BaseSelect.Portal>
    </BaseSelect.Root>
  );
}
