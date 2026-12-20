import { Select as BaseSelect } from '@base-ui/react/select';
import { Check, ChevronDown } from 'lucide-react';
import { buttonVariants } from './button';

export function Select({
  'aria-label': ariaLabel,
  label,
  items,
  value,
  onValueChange,
}: {
  'aria-label': string;
  label?: string;
  items: readonly { value: string; label: string }[];
  value: string;
  onValueChange: (value: string) => void;
}) {
  return (
    <BaseSelect.Root<string> items={items} value={value} onValueChange={(next) => onValueChange(next ?? '')}>
      <BaseSelect.Trigger
        aria-label={ariaLabel}
        className={buttonVariants({
          variant: 'outline',
          size: 'sm',
          className: 'min-w-0 max-w-full gap-1.5 px-2.5 shadow-sm focus-visible:ring-inset data-[popup-open]:bg-accent',
        })}
      >
        {label && <span className="text-muted-foreground">{label}</span>}
        <BaseSelect.Value className="max-w-[22rem] truncate" />
        <BaseSelect.Icon className="text-muted-foreground">
          <ChevronDown />
        </BaseSelect.Icon>
      </BaseSelect.Trigger>
      <BaseSelect.Portal>
        <BaseSelect.Positioner align="end" sideOffset={4} alignItemWithTrigger={false} className="z-20 outline-none">
          <BaseSelect.Popup
            aria-label={ariaLabel}
            className="max-h-[min(20rem,var(--available-height))] min-w-[var(--anchor-width)] max-w-[min(30rem,var(--available-width))] overflow-y-auto overscroll-contain rounded-md border border-border bg-card p-1 text-xs text-card-foreground shadow-md outline-none"
          >
            {items.map((item) => (
              <BaseSelect.Item
                key={item.value}
                value={item.value}
                label={item.label}
                className="grid cursor-pointer select-none grid-cols-[1rem_minmax(0,1fr)] items-center gap-2 rounded px-2 py-1.5 outline-none data-[highlighted]:bg-accent data-[highlighted]:text-accent-foreground"
              >
                <BaseSelect.ItemIndicator className="col-start-1 row-start-1">
                  <Check className="size-4" aria-hidden />
                </BaseSelect.ItemIndicator>
                <BaseSelect.ItemText className="col-start-2 row-start-1 wrap-anywhere">
                  {item.label}
                </BaseSelect.ItemText>
              </BaseSelect.Item>
            ))}
          </BaseSelect.Popup>
        </BaseSelect.Positioner>
      </BaseSelect.Portal>
    </BaseSelect.Root>
  );
}
